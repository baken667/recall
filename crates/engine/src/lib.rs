//! What people and AI do with a knowledge base. Shared by the CLI and MCP.
//! Answers are plain text: it costs fewer tokens than JSON.

pub mod archive;
mod folders;
mod text;

use std::{
    collections::{HashMap, HashSet, VecDeque},
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

use anyhow::{Context, Result, bail, ensure};
use bytes::Bytes;
use recall_core::Doc;
pub use recall_core::check_tag;
pub use recall_index::{Arrow, Edge, Listed, Page};
use recall_index::{Index, LOG_RETENTION_MS, State, VERSION};
use recall_storage::{
    Loaded, Policy, Workspace,
    journal::{Action, Entry, Journal, Who},
    now_ms,
};
use tokio::sync::Mutex;
use ulid::Ulid;

pub use folders::check as check_folder;
pub use text::tokens;

pub const SEARCH_BUDGET: usize = 400;
pub const READ_BUDGET: usize = 2000;

/// A page with this many loose updates is compacted by whoever writes next.
const MAX_UPDATES: usize = 50;
/// Documents kept in memory.
const MAX_DOCS: usize = 32;
/// No more than this share of a search budget goes to one hit.
const HIT_SHARE: usize = 4;
const MAX_HITS: usize = 20;
const MAX_LINKS: usize = 50;

pub struct Engine {
    ws: Workspace,
    /// Also keeps writes of one process in order.
    index: Mutex<Cached>,
    /// How old the index may be when answering.
    max_age: Duration,
    /// Something was written since the index was last refreshed.
    dirty: AtomicBool,
    author: Option<Author>,
}

/// For the command and MCP, where everything is done by one person or AI.
struct Author {
    journal: Journal,
    who: Who,
    project: String,
}

struct Cached {
    index: Index,
    synced: Option<Instant>,
    /// Documents opened lately, the newest last. The bucket may be far away, and reading one
    /// takes three requests in a row. A copy is only used while the index knows the same text.
    docs: VecDeque<(String, Loaded)>,
}

impl Cached {
    fn keep(&mut self, id: &str, loaded: Loaded) {
        self.docs.retain(|(known, _)| known != id);
        if self.docs.len() >= MAX_DOCS {
            self.docs.pop_front();
        }
        self.docs.push_back((id.to_owned(), loaded));
    }

    /// Takes the copy out, so a failure later leaves no half-changed one behind.
    fn take(&mut self, id: &str) -> Result<Option<Loaded>> {
        let Some(at) = self.docs.iter().position(|(known, _)| known == id) else {
            return Ok(None);
        };
        let found = self.docs.remove(at).map(|(_, loaded)| loaded);
        let known = self.index.state(id)?;
        Ok(found.filter(|loaded| known == Some(State::of(&loaded.doc))))
    }
}

impl std::ops::Deref for Cached {
    type Target = Index;
    fn deref(&self) -> &Index {
        &self.index
    }
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct Found {
    pub id: String,
    pub title: String,
    pub path: String,
    pub text: String,
}

pub struct NewPage {
    pub folder: String,
    pub title: String,
    pub text: String,
}

fn new_doc(folder: &str, title: &str, text: &str) -> Result<Doc> {
    let doc = Doc::new(title, text)?;
    if !folder.is_empty() {
        doc.set_folder(folder)?;
    }
    Ok(doc)
}

/// Takes `#tags` out of a query: what is left is searched on pages that have all of them.
/// A tag nobody uses stays a word.
fn split_tags(index: &Index, query: &str) -> Result<(Option<Vec<Listed>>, String)> {
    if !query.contains('#') {
        return Ok((None, query.to_owned()));
    }
    let mut pages = index.pages()?;
    let known = pages.clone();
    let (mut tagged, mut words) = (false, vec![]);
    for word in query.split_whitespace() {
        let tag = word.starts_with('#').then(|| check_tag(word)).flatten();
        match tag.filter(|tag| known.iter().any(|page| page.has_tag(tag))) {
            Some(tag) => {
                tagged = true;
                pages.retain(|page| page.has_tag(tag));
            }
            None => words.push(word),
        }
    }
    Ok((tagged.then_some(pages), words.join(" ")))
}

fn page_list(pages: &[Listed], budget: usize) -> String {
    if pages.is_empty() {
        return "Nothing found.".into();
    }
    let lines = pages.iter().map(|page| {
        let tags: String = page.tags.iter().map(|tag| format!(" #{tag}")).collect();
        format!("[{}] {}{tags}", page.id, page.title)
    });
    fit(lines.collect(), budget)
}

/// The most used first.
fn tag_list(pages: &[Listed], budget: usize) -> String {
    let mut counts: HashMap<String, (String, usize)> = HashMap::new();
    for tag in pages.iter().flat_map(|page| &page.tags) {
        counts
            .entry(tag.to_lowercase())
            .or_insert_with(|| (tag.clone(), 0))
            .1 += 1;
    }
    if counts.is_empty() {
        return "No tags yet.".into();
    }
    let mut counts: Vec<_> = counts.into_iter().collect();
    counts.sort_by(|(a, (_, x)), (b, (_, y))| y.cmp(x).then(a.cmp(b)));
    let lines = counts.iter().map(|(_, (tag, count))| format!("#{tag} {count}"));
    fit(lines.collect(), budget)
}

/// As many lines as the budget allows, at least one.
fn fit(lines: Vec<String>, budget: usize) -> String {
    let (mut answer, mut used) = (String::new(), 0);
    for (n, line) in lines.iter().enumerate() {
        used += tokens(line) + 1;
        if n > 0 && used > budget {
            return format!("{answer}and {} more", lines.len() - n);
        }
        answer += line;
        answer.push('\n');
    }
    answer.trim_end().to_owned()
}

impl Engine {
    /// `cache` is a file that can be deleted at any time.
    pub async fn open(ws: Workspace, cache: &Path) -> Result<Self> {
        let index = if cache.exists() {
            Index::open(cache)?
        } else {
            Index::restore(&ws, cache).await?
        };
        Ok(Self {
            ws,
            index: Mutex::new(Cached {
                index,
                synced: None,
                docs: VecDeque::new(),
            }),
            max_age: Duration::ZERO,
            dirty: AtomicBool::new(false),
            author: None,
        })
    }

    /// For a server: many requests in a row then cost one look at the bucket.
    /// Changes made through this engine are always visible at once.
    pub fn with_max_age(mut self, max_age: Duration) -> Self {
        self.max_age = max_age;
        self
    }

    /// Records changes in the journal. A server records them itself, since people differ there.
    pub fn with_author(mut self, journal: Journal, who: Who, project: &str) -> Self {
        self.author = Some(Author {
            journal,
            who,
            project: project.into(),
        });
        self
    }

    /// The change is already made, so a failure here must not look like a failed change.
    async fn record(&self, action: Action, page: Option<&str>, subject: &str) -> &'static str {
        let Some(author) = &self.author else { return "" };
        let entry = Entry {
            who: author.who.clone(),
            action,
            project: Some(author.project.clone()),
            page: page.map(Into::into),
            subject: subject.into(),
            detail: None,
        };
        match author.journal.add(entry).await {
            Ok(()) => "",
            Err(_) => " (not recorded in the journal)",
        }
    }

    async fn append(&self, id: &str, update: Vec<u8>) -> Result<()> {
        self.ws.append(id, update).await?;
        self.dirty.store(true, Ordering::Relaxed);
        Ok(())
    }

    /// Writes one change and takes it into the index and the memory, so nothing is read back.
    async fn save(
        &self,
        cached: &mut Cached,
        id: &str,
        before: Option<&State>,
        loaded: Loaded,
        data: Vec<u8>,
    ) -> Result<()> {
        let entry = self.ws.append(id, data).await?;
        // The change is already saved, so trouble with the index only means a full look later.
        match cached.index.absorb(&entry, before, &loaded) {
            Ok(true) => cached.keep(id, loaded),
            _ => self.dirty.store(true, Ordering::Relaxed),
        }
        Ok(())
    }

    async fn refresh(&self, cached: &mut Cached) -> Result<()> {
        let dirty = self.dirty.swap(false, Ordering::Relaxed);
        if dirty || cached.synced.is_none_or(|at| at.elapsed() >= self.max_age) {
            cached.synced = None; // stays so if the sync fails
            let started = Instant::now();
            cached.index.sync(&self.ws).await?;
            cached.synced = Some(started);
        }
        Ok(())
    }

    /// Finds blocks for a question and fits them into `budget` tokens.
    pub async fn search(&self, query: &str, budget: usize) -> Result<String> {
        let mut index = self.index.lock().await;
        self.refresh(&mut index).await?;
        if query.trim() == "#" {
            return Ok(tag_list(&index.pages()?, budget));
        }
        let (tagged, query) = split_tags(&index, query)?;
        let query = query.as_str();
        if let Some(pages) = tagged.as_ref().filter(|_| query.is_empty()) {
            return Ok(page_list(pages, budget));
        }
        let hits = index.search_in(tagged.as_deref(), query, false, MAX_HITS)?;
        if hits.is_empty() {
            return Ok("Nothing found.".into());
        }
        let wanted: HashSet<_> = index.stems(query).into_iter().collect();
        let matches = |part: &str| {
            let found: HashSet<_> = index.stems(part).into_iter().collect();
            wanted.intersection(&found).count()
        };
        let mut answer = String::new();
        for hit in &hits {
            let path = if hit.path.is_empty() {
                String::new()
            } else {
                format!(" › {}", hit.path)
            };
            let head = format!("[{}#{}] {}{path}\n", hit.doc, hit.pos, hit.title);
            let text = text::excerpt(&hit.text, budget / HIT_SHARE, matches);
            let item = format!("{head}{text}\n\n");
            if !answer.is_empty() && tokens(&answer) + tokens(&item) > budget {
                break;
            }
            answer += &item;
        }
        Ok(answer.trim_end().to_owned())
    }

    /// `page`, `page#5` or `page#5-9`, where `page` is an id or a title.
    /// A page that does not fit into `budget` is answered with its outline.
    pub async fn read(&self, reference: &str, budget: usize) -> Result<String> {
        let mut index = self.index.lock().await;
        self.refresh(&mut index).await?;
        let (page, span) = resolve(&index, reference)?;
        let places = index.places(&page.id)?;
        let head = format!("[{}] {}\n\n", page.id, page.title);

        let (first, last) = match span {
            Some((first, last)) => {
                let Some(start) = places.iter().position(|p| p.pos == first) else {
                    bail!(
                        "{} has no block #{first}; blocks are 1 to {}",
                        page.title,
                        places.len()
                    );
                };
                let end = match last {
                    Some(last) => places.partition_point(|p| p.pos <= last).max(start + 1),
                    None => section_end(&places, start),
                };
                (start, end)
            }
            None if tokens(&page.body) <= budget => return Ok(head + page.body.trim_end()),
            None if places.iter().any(|p| p.heading > 0) => {
                return Ok(head + &outline(&page, &places, budget));
            }
            None => (0, places.len()),
        };

        let start = places[first].range.start;
        let mut end = first + 1;
        while end < last && tokens(&page.body[start..places[end].range.end]) <= budget {
            end += 1;
        }
        let whole = &page.body[start..places[end - 1].range.end];
        let shown = text::cut(whole, budget.max(1));
        let mut answer = head + shown;
        if shown.len() < whole.len() {
            answer += "\n\n(block cut, raise the budget to see all of it)";
        }
        if end < places.len() {
            answer += &format!("\n\n(next: {}#{})", page.id, places[end].pos);
        }
        Ok(answer)
    }

    /// Links from the page and to it; with `depth` over 1 also pages further away.
    pub async fn links(&self, reference: &str, depth: usize) -> Result<String> {
        let mut index = self.index.lock().await;
        self.refresh(&mut index).await?;
        let page = resolve(&index, reference)?.0;
        let edges = index.edges(&page.id)?;
        if edges.is_empty() {
            return Ok(format!("{} has no links.", page.title));
        }
        let mut lines = vec![format!("[{}] {}", page.id, page.title)];
        for edge in edges.iter().take(MAX_LINKS) {
            let arrow = if edge.outgoing { "→" } else { "←" };
            let relation = if edge.relation.is_empty() {
                String::new()
            } else {
                format!("{}: ", edge.relation)
            };
            let id = edge
                .id
                .as_ref()
                .map_or("no such page".into(), |id| format!("[{id}]"));
            lines.push(format!("{arrow} {relation}{} {id}", edge.title));
        }
        if edges.len() > MAX_LINKS {
            lines.push(format!("and {} more", edges.len() - MAX_LINKS));
        }
        if depth > 1 {
            for (id, far) in index.neighbors(&page.id, depth, MAX_LINKS)? {
                if far > 1
                    && let Some(found) = index.find(&id)?.first()
                {
                    lines.push(format!("{far} steps: {} [{id}]", found.title));
                }
            }
        }
        Ok(lines.join("\n"))
    }

    pub async fn list(&self) -> Result<Vec<Listed>> {
        let mut index = self.index.lock().await;
        self.refresh(&mut index).await?;
        index.pages()
    }

    /// All pages with their text.
    pub async fn pages(&self) -> Result<Vec<Page>> {
        let mut index = self.index.lock().await;
        self.refresh(&mut index).await?;
        let mut pages = vec![];
        for page in index.pages()? {
            pages.extend(index.find(&page.id)?);
        }
        Ok(pages)
    }

    /// Creates a page, or adds text to the end of the one with this title or id.
    pub async fn write(&self, title: &str, text: &str) -> Result<String> {
        self.write_in("", title, text).await
    }

    /// The same; a new page is put into `folder`. An existing one stays where it is.
    pub async fn write_in(&self, folder: &str, title: &str, text: &str) -> Result<String> {
        let folder = folders::check(folder)?;
        let mut index = self.index.lock().await;
        self.refresh(&mut index).await?;
        match index.find(title)?.as_slice() {
            [] => self.create(&folder, title, text).await,
            [page] => self.add(&page.id, &page.title, text).await,
            several => bail!(ambiguous(title, several)),
        }
    }

    /// Creates many pages at once. Titles that already exist are returned untouched.
    pub async fn import(&self, pages: Vec<NewPage>) -> Result<Vec<String>> {
        let mut index = self.index.lock().await;
        self.refresh(&mut index).await?;
        let (mut skipped, mut new) = (vec![], vec![]);
        for mut page in pages {
            if index.find(&page.title)?.is_empty() {
                page.folder = folders::check(&page.folder)?;
                new.push(page)
            } else {
                skipped.push(page.title)
            }
        }
        for chunk in new.chunks(32) {
            let mut tasks = tokio::task::JoinSet::new();
            for page in chunk {
                let snapshot =
                    new_doc(&page.folder, check_title(&page.title)?, page.text.trim())?.snapshot()?;
                let ws = self.ws.clone();
                tasks.spawn(async move { ws.append(&new_id(), snapshot).await });
            }
            self.dirty.store(true, Ordering::Relaxed);
            while let Some(result) = tasks.join_next().await {
                result??;
            }
        }
        if !new.is_empty() {
            self.record(Action::PagesImported, None, &new.len().to_string())
                .await;
        }
        Ok(skipped)
    }

    /// Replaces a fragment that occurs on the page exactly once.
    pub async fn edit(&self, reference: &str, old: &str, new: &str) -> Result<String> {
        let mut index = self.index.lock().await;
        self.refresh(&mut index).await?;
        let page = resolve(&index, reference)?.0;
        let note = self.change(&page.id, |doc| doc.replace(old, new)).await?;
        let recorded = self.record(Action::PageEdited, Some(&page.id), &page.title).await;
        Ok(format!("Edited [{}] {}{note}{recorded}", page.id, page.title))
    }

    /// Adds `relation:: [[to]]` to the page. The target may not exist yet.
    pub async fn link(&self, from: &str, relation: &str, to: &str) -> Result<String> {
        let relation = relation.trim();
        ensure!(
            !relation.contains(['\n', '[', ']', ':']),
            "a relation is a few words without brackets or colons"
        );
        let mut index = self.index.lock().await;
        self.refresh(&mut index).await?;
        let page = resolve(&index, from)?.0;
        let target = match index.find(to)?.as_slice() {
            [] => check_title(to)?.to_owned(),
            [found] => found.title.clone(),
            several => bail!(ambiguous(to, several)),
        };
        ensure!(
            !target.contains(['[', ']', '|', '#']),
            "a page with any of [ ] | # in its title cannot be linked to"
        );
        let wanted = target.to_lowercase();
        let exists = |e: &recall_index::Edge| {
            e.outgoing && e.relation == relation && e.title.trim().to_lowercase() == wanted
        };
        if index.edges(&page.id)?.iter().any(exists) {
            return Ok("Already linked.".into());
        }
        let line = if relation.is_empty() {
            format!("[[{target}]]")
        } else {
            format!("{relation}:: [[{target}]]")
        };
        let note = self
            .change(&page.id, |doc| {
                let body = doc.body();
                let after_link = body.lines().last().is_some_and(|l| l.contains(":: [["));
                let gap = match gap(&body) {
                    "\n\n" if after_link => "\n",
                    gap => gap,
                };
                doc.append(&format!("{gap}{line}"))
            })
            .await?;
        let recorded = self.record(Action::PageEdited, Some(&page.id), &page.title).await;
        Ok(format!("Linked {} → {target}{note}{recorded}", page.title))
    }

    pub async fn page(&self, id: &str) -> Result<Option<Page>> {
        let mut index = self.index.lock().await;
        self.refresh(&mut index).await?;
        Ok(index.find(id)?.into_iter().find(|page| page.id == id))
    }

    pub async fn edges(&self, id: &str) -> Result<Vec<Edge>> {
        let mut index = self.index.lock().await;
        self.refresh(&mut index).await?;
        index.edges(id)
    }

    /// Links of all pages.
    pub async fn all_links(&self) -> Result<Vec<Arrow>> {
        let mut index = self.index.lock().await;
        self.refresh(&mut index).await?;
        index.all_edges()
    }

    /// Search for people: one best place per page.
    pub async fn find(&self, query: &str, limit: usize) -> Result<Vec<Found>> {
        let mut index = self.index.lock().await;
        self.refresh(&mut index).await?;
        let (tagged, query) = split_tags(&index, query)?;
        let query = query.as_str();
        if let Some(pages) = tagged.as_ref().filter(|_| query.is_empty()) {
            let found = pages.iter().take(limit).map(|page| Found {
                id: page.id.clone(),
                title: page.title.clone(),
                path: String::new(),
                text: String::new(),
            });
            return Ok(found.collect());
        }
        let wanted: HashSet<_> = index.stems(query).into_iter().collect();
        let start = recall_index::unfinished(query);
        let matches = |part: &str| {
            let found: HashSet<_> = index.stems(part).into_iter().collect();
            let begun = |start: &String| found.iter().any(|word| word.starts_with(start));
            wanted.intersection(&found).count() + usize::from(start.as_ref().is_some_and(begun))
        };
        let mut found: Vec<Found> = vec![];
        for hit in index.search_in(tagged.as_deref(), query, true, limit * 4)? {
            if found.len() < limit && found.iter().all(|f| f.id != hit.doc) {
                let text = text::excerpt(&hit.text, 60, matches);
                found.push(Found {
                    id: hit.doc,
                    title: hit.title,
                    path: hit.path,
                    text,
                });
            }
        }
        Ok(found)
    }

    /// Creates an empty page; a number is added to a title that is taken.
    pub async fn create_page(&self, folder: &str, title: &str) -> Result<Listed> {
        let folder = folders::check(folder)?;
        let title = check_title(title)?;
        let mut index = self.index.lock().await;
        self.refresh(&mut index).await?;
        for n in 1.. {
            let name = if n == 1 {
                title.to_owned()
            } else {
                format!("{title} {n}")
            };
            if index.find(&name)?.is_empty()
                && let Claim::Ours(id) = self.claim(&name).await?
            {
                let doc = new_doc(&folder, &name, "")?;
                let loaded = Loaded {
                    doc,
                    snapshots: vec![],
                    updates: 1,
                };
                let data = loaded.doc.snapshot()?;
                self.save(&mut index, &id, None, loaded, data).await?;
                return Ok(Listed {
                    id,
                    title: name,
                    folder,
                    tags: vec![],
                });
            }
        }
        unreachable!("some number is always free")
    }

    /// The whole document for an editor. Merging it twice is harmless.
    pub async fn snapshot(&self, id: &str) -> Result<Vec<u8>> {
        let mut index = self.index.lock().await;
        self.refresh(&mut index).await?;
        let loaded = match index.take(id)? {
            Some(loaded) => loaded,
            None => self.ws.load(id).await?,
        };
        let snapshot = loaded.doc.snapshot()?;
        index.keep(id, loaded);
        Ok(snapshot)
    }

    /// Saves an update made in an editor. Title, folder and deletion have their own operations,
    /// so an update that touches them is refused.
    pub async fn apply(&self, id: &str, update: Vec<u8>) -> Result<()> {
        // Keeps writes of this process in order.
        let mut index = self.index.lock().await;
        let kept = index.take(id)?;
        let was_kept = kept.is_some();
        let mut loaded = match kept {
            Some(loaded) => loaded,
            None => self.ws.load(id).await?,
        };
        let mut before = State::of(&loaded.doc);
        loaded.doc.import(&update).context("damaged update")?;
        if loaded.doc.is_incomplete() && was_kept {
            // It builds on something this process has not seen.
            loaded = self.ws.load(id).await?;
            before = State::of(&loaded.doc);
            loaded.doc.import(&update).context("damaged update")?;
        }
        ensure!(
            !loaded.doc.is_incomplete(),
            "the update is based on changes that were not saved"
        );
        ensure!(!before.is_deleted(), "the page is deleted");
        ensure!(
            before.differs_only_in_text(&State::of(&loaded.doc)),
            "the update may only change the text"
        );
        loaded.updates += 1;
        let updates = loaded.updates;
        self.save(&mut index, id, Some(&before), loaded, update).await?;
        self.tidy(id, updates).await;
        Ok(())
    }

    /// Renames the page and the links to it. Returns false if the title is taken.
    pub async fn rename(&self, id: &str, title: &str) -> Result<bool> {
        let title = check_title(title)?;
        let mut index = self.index.lock().await;
        self.refresh(&mut index).await?;
        let Some(page) = index.find(id)?.into_iter().find(|p| p.id == id) else {
            bail!("no such page")
        };
        if page.title == title {
            return Ok(true);
        }
        // Changing only the case keeps the reservation.
        if page.title.to_lowercase() != title.to_lowercase() {
            if !index.find(title)?.is_empty() {
                return Ok(false);
            }
            let claimed = self.claim_for(title, id).await?;
            if !matches!(claimed, Claim::Ours(_)) {
                return Ok(false);
            }
        }
        self.change(id, |doc| doc.set_title(title)).await?;
        for source in index
            .edges(id)?
            .into_iter()
            .filter(|e| !e.outgoing)
            .filter_map(|e| e.id)
        {
            self.change(&source, |doc| {
                doc.set_body(&recall_core::rename_links(&doc.body(), &page.title, title))
            })
            .await?;
        }
        // A page may link to itself; such links are not among the incoming ones.
        self.change(id, |doc| {
            doc.set_body(&recall_core::rename_links(&doc.body(), &page.title, title))
        })
        .await?;
        Ok(true)
    }

    /// All tags with the number of pages.
    pub async fn tags(&self) -> Result<String> {
        self.search("#", usize::MAX).await
    }

    /// Renames the tag on every page, together with tags inside it. Returns how many pages changed.
    pub async fn rename_tag(&self, old: &str, new: &str) -> Result<usize> {
        let new = recall_core::check_tag(new).context("not a name of a tag")?;
        let mut index = self.index.lock().await;
        self.refresh(&mut index).await?;
        let pages = index.pages()?;
        let mut count = 0;
        for page in pages.iter().filter(|page| page.has_tag(old)) {
            self.change(&page.id, |doc| {
                doc.set_body(&recall_core::rename_tag(&doc.body(), old, new))
            })
            .await?;
            count += 1;
        }
        Ok(count)
    }

    pub async fn put_file(&self, name: &str, data: Bytes) -> Result<()> {
        self.ws.put_blob(name, data).await
    }

    pub async fn file(&self, name: &str) -> Result<Option<Bytes>> {
        self.ws.blob(name).await
    }

    pub async fn delete(&self, reference: &str) -> Result<String> {
        let mut index = self.index.lock().await;
        self.refresh(&mut index).await?;
        let page = resolve(&index, reference)?.0;
        self.change(&page.id, Doc::delete).await?;
        let recorded = self
            .record(Action::PageDeleted, Some(&page.id), &page.title)
            .await;
        Ok(format!("Deleted [{}] {}{recorded}", page.id, page.title))
    }

    /// Folds updates into snapshots and publishes a packed index for a fast start elsewhere.
    pub async fn maintain(&self) -> Result<String> {
        let before_ms = now_ms().saturating_sub(LOG_RETENTION_MS);
        let done = self
            .ws
            .compact(Policy {
                before_ms,
                max_updates: MAX_UPDATES,
            })
            .await?;
        let mut index = self.index.lock().await;
        self.refresh(&mut index).await?;
        self.ws.put_index(VERSION, index.pack()?).await?;
        Ok(format!(
            "Compacted {} updates of {} pages, index published.",
            done.entries, done.docs
        ))
    }

    /// Other processes may be creating the same page right now; then the text goes to theirs.
    async fn create(&self, folder: &str, title: &str, text: &str) -> Result<String> {
        let title = check_title(title)?;
        match self.claim(title).await? {
            Claim::Ours(id) => {
                self.append(&id, new_doc(folder, title, text.trim())?.snapshot()?)
                    .await?;
                let recorded = self.record(Action::PageCreated, Some(&id), title).await;
                Ok(format!("Created [{id}] {title}{recorded}"))
            }
            Claim::Taken(id) => self.add(&id, title, text).await,
        }
    }

    async fn claim(&self, title: &str) -> Result<Claim> {
        self.claim_for(title, &new_id()).await
    }

    async fn claim_for(&self, title: &str, id: &str) -> Result<Claim> {
        let key = title.to_lowercase();
        for attempt in 0.. {
            let holder = self.ws.claim_title(&key, attempt, id).await?;
            if holder == id {
                break;
            }
            if self.wait_for(&holder).await? {
                let doc = self.ws.load(&holder).await?.doc;
                if !doc.is_deleted() && doc.title().trim().to_lowercase() == key {
                    return Ok(Claim::Taken(holder));
                }
            }
            // Deleted, renamed, or its creator crashed: the title is free again.
        }
        Ok(Claim::Ours(id.to_owned()))
    }

    async fn wait_for(&self, id: &str) -> Result<bool> {
        for _ in 0..20 {
            if self.ws.exists(id).await? {
                return Ok(true);
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        Ok(false)
    }

    async fn add(&self, id: &str, title: &str, text: &str) -> Result<String> {
        let addition = text.trim();
        ensure!(!addition.is_empty(), "nothing to add");
        let note = self
            .change(id, |doc| doc.append(&format!("{}{addition}", gap(&doc.body()))))
            .await?;
        let recorded = self.record(Action::PageEdited, Some(id), title).await;
        Ok(format!("Added to [{id}] {title}{note}{recorded}"))
    }

    /// Returns a note for the user, usually empty.
    async fn change(&self, id: &str, change: impl FnOnce(&Doc) -> Result<()>) -> Result<String> {
        let loaded = self.ws.load(id).await?;
        let before = loaded.doc.version();
        change(&loaded.doc)?;
        if loaded.doc.version() == before {
            return Ok(String::new());
        }
        self.append(id, loaded.doc.updates_since(&before)?).await?;
        Ok(self.tidy(id, loaded.updates + 1).await)
    }

    /// Returns a note for the user, usually empty: the change is already saved,
    /// so a failure here must not look like a failure to save.
    async fn tidy(&self, id: &str, updates: usize) -> String {
        if updates < MAX_UPDATES {
            return String::new();
        }
        match self
            .ws
            .compact_one(
                id,
                Policy {
                    before_ms: 0,
                    max_updates: MAX_UPDATES,
                },
            )
            .await
        {
            Ok(_) => String::new(),
            Err(e) => format!(" (saved, but compaction failed: {e})"),
        }
    }
}

enum Claim {
    Ours(String),
    Taken(String),
}

type Span = (usize, Option<usize>);

fn resolve(index: &Index, reference: &str) -> Result<(Page, Option<Span>)> {
    let reference = reference.trim().trim_start_matches('[').trim_end_matches(']');
    // A title may contain # itself, so the whole reference is tried first.
    let mut pages = index.find(reference)?;
    let mut span = None;
    if pages.is_empty()
        && let Some((name, blocks)) = reference.rsplit_once('#')
        && let Some(found) = parse_span(blocks)
    {
        pages = index.find(name)?;
        span = Some(found);
    }
    match pages.len() {
        0 => bail!("no page {reference:?}, try search"),
        1 => Ok((pages.remove(0), span)),
        _ => bail!(ambiguous(reference, &pages)),
    }
}

fn parse_span(text: &str) -> Option<Span> {
    match text.split_once('-') {
        Some((first, last)) => Some((first.parse().ok()?, Some(last.parse().ok()?))),
        None => Some((text.parse().ok()?, None)),
    }
}

fn ambiguous(title: &str, pages: &[Page]) -> String {
    let ids: Vec<_> = pages.iter().map(|p| p.id.as_str()).collect();
    format!(
        "several pages are called {title:?}, use an id: {}",
        ids.join(", ")
    )
}

/// A heading covers everything up to the next heading of its level; other blocks, up to any heading.
fn section_end(places: &[recall_index::Place], start: usize) -> usize {
    let level = match places[start].heading {
        0 => 6,
        level => level,
    };
    let ends = |p: &recall_index::Place| (1..=level).contains(&p.heading);
    places[start + 1..]
        .iter()
        .position(ends)
        .map_or(places.len(), |n| start + 1 + n)
}

/// Headings with references and sizes, as deep as the budget allows.
fn outline(page: &Page, places: &[recall_index::Place], budget: usize) -> String {
    let render = |deepest: u8| {
        let mut lines = vec![format!(
            "Too long to show (~{} tokens). Sections:",
            tokens(&page.body)
        )];
        for (n, place) in places
            .iter()
            .enumerate()
            .filter(|(_, p)| (1..=deepest).contains(&p.heading))
        {
            let end = places[section_end(places, n) - 1].range.end;
            let title = page.body[place.range.clone()].trim_start_matches('#').trim();
            let size = tokens(&page.body[place.range.start..end]);
            let indent = "  ".repeat(place.heading as usize - 1);
            lines.push(format!("{indent}#{} {title} (~{size})", place.pos));
        }
        lines.join("\n")
    };
    let top = places
        .iter()
        .map(|p| p.heading)
        .filter(|h| *h > 0)
        .min()
        .unwrap_or(1);
    let fitting = (top..=6).rev().map(render).find(|text| tokens(text) <= budget);
    fitting.unwrap_or_else(|| format!("{}…", text::cut(&render(top), budget)))
}

fn check_title(title: &str) -> Result<&str> {
    let title = title.trim();
    ensure!(
        !title.is_empty() && !title.contains('\n'),
        "a title is one non-empty line"
    );
    Ok(title)
}

/// Short, because ids are repeated in every answer.
fn new_id() -> String {
    const LENGTH: usize = 10;
    let random = Ulid::generate().to_string().to_lowercase();
    random[random.len() - LENGTH..].to_owned()
}

/// What to put between the text and a new block after it.
fn gap(body: &str) -> &'static str {
    if body.trim().is_empty() || body.ends_with("\n\n") {
        ""
    } else if body.ends_with('\n') {
        "\n"
    } else {
        "\n\n"
    }
}
