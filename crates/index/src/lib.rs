//! Disposable SQLite index over a workspace: full-text search and graph.

use std::{
    collections::{HashMap, HashSet},
    io::Cursor,
    ops::Range,
    path::Path,
    time::{Duration, Instant},
};

use anyhow::{Context, Result};
use futures::{StreamExt, TryStreamExt, stream};
use recall_storage::{Loaded, LogEntry, Snapshots, Workspace, now_ms};
use rusqlite::{Connection, ErrorCode, OptionalExtension, params};
use rust_stemmers::{Algorithm, Stemmer};

/// Updates and notices stay in the log at least this long.
/// An index that slept longer compares all snapshots instead of reading the tail.
pub const LOG_RETENTION_MS: u64 = 60 * 60 * 1000;
/// Tolerated clock difference between writers plus the longest upload.
const CLOCK_MARGIN_MS: u64 = 5 * 60 * 1000;
const PARALLEL: usize = 64;

/// Change it together with the schema, the block rules or the stemming:
/// indexes of other versions are thrown away and rebuilt.
pub const VERSION: u32 = 4;
const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS meta(key TEXT PRIMARY KEY, value INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS docs(
  id TEXT PRIMARY KEY, title TEXT NOT NULL, key TEXT NOT NULL, body TEXT NOT NULL,
  deleted INTEGER NOT NULL, snapshots TEXT NOT NULL, folder TEXT NOT NULL);
CREATE INDEX IF NOT EXISTS docs_key ON docs(key);
CREATE TABLE IF NOT EXISTS blocks(
  id INTEGER PRIMARY KEY, doc TEXT NOT NULL, pos INTEGER NOT NULL, heading INTEGER NOT NULL,
  path TEXT NOT NULL, start INTEGER NOT NULL, end INTEGER NOT NULL);
CREATE UNIQUE INDEX IF NOT EXISTS blocks_doc ON blocks(doc, pos);
CREATE TABLE IF NOT EXISTS edges(
  src TEXT NOT NULL, relation TEXT NOT NULL, target TEXT NOT NULL, key TEXT NOT NULL,
  PRIMARY KEY(src, relation, key)) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS edges_key ON edges(key);
CREATE TABLE IF NOT EXISTS tags(
  doc TEXT NOT NULL, key TEXT NOT NULL, name TEXT NOT NULL, PRIMARY KEY(doc, key)) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS seen(entry TEXT PRIMARY KEY, ms INTEGER NOT NULL) WITHOUT ROWID;
CREATE VIRTUAL TABLE IF NOT EXISTS fts USING fts5(path, text, content='', contentless_delete=1);
";

#[derive(Debug, Clone, PartialEq)]
pub struct Hit {
    pub doc: String,
    pub title: String,
    pub pos: usize,
    pub path: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Page {
    pub id: String,
    pub title: String,
    pub body: String,
    pub folder: String,
}

/// What the index keeps of a document, to tell whether a copy of it is current.
#[derive(Debug, Clone, PartialEq)]
pub struct State {
    title: String,
    body: String,
    folder: String,
    deleted: bool,
}

impl State {
    pub fn of(doc: &recall_core::Doc) -> Self {
        let deleted = doc.is_deleted();
        Self {
            title: doc.title(),
            body: if deleted { String::new() } else { doc.body() },
            folder: doc.folder(),
            deleted,
        }
    }

    pub fn is_deleted(&self) -> bool {
        self.deleted
    }

    pub fn differs_only_in_text(&self, other: &Self) -> bool {
        (&self.title, &self.folder, self.deleted) == (&other.title, &other.folder, other.deleted)
    }
}

/// A page in a list.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Listed {
    pub id: String,
    pub title: String,
    pub folder: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
}

/// Where a block is; `heading` is 0 for anything but a heading.
#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    pub pos: usize,
    pub heading: u8,
    pub range: Range<usize>,
}

/// A link from one page to another.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Arrow {
    pub from: String,
    /// `None` if there is no such page yet.
    pub to: Option<String>,
    pub title: String,
    pub relation: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Edge {
    pub outgoing: bool,
    pub relation: String,
    pub title: String,
    /// `None` if the target page does not exist yet.
    pub id: Option<String>,
}

#[derive(Debug, Default, PartialEq)]
pub struct Synced {
    pub docs: usize,
    pub full: bool,
}

pub struct Index {
    db: Connection,
    ru: Stemmer,
    en: Stemmer,
}

/// What one sync has to read.
struct Plan {
    log: Vec<LogEntry>,
    fresh: Vec<LogEntry>,
    snapshots: Option<Snapshots>,
    stale: HashSet<String>,
}

/// Another process may hold the lock while it builds the index.
const BUSY: Duration = Duration::from_secs(120);

/// The last word of a query, if something can be typed after it. One letter would match too much.
pub fn unfinished(query: &str) -> Option<String> {
    let start = query
        .rfind(|c: char| !c.is_alphanumeric())
        .map_or(0, |at| at + query[at..].chars().next().map_or(0, char::len_utf8));
    let word = query[start..].to_lowercase().replace('ё', "е");
    (word.chars().count() > 1).then_some(word)
}

impl Listed {
    /// `work` is also on pages with `work/plans`.
    pub fn has_tag(&self, tag: &str) -> bool {
        let wanted = key(tag);
        self.tags.iter().any(|tag| {
            let tag = key(tag);
            tag.strip_prefix(&wanted)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
        })
    }
}

impl Index {
    /// Opens an index file; one of another version is replaced with an empty one.
    pub fn open(path: &Path) -> Result<Self> {
        let db = Connection::open(path)?;
        db.busy_timeout(BUSY)?;
        let version: u32 = db.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if version == 0 || version == VERSION {
            return Self::init(db);
        }
        drop(db);
        for suffix in ["", "-wal", "-shm"] {
            let mut file = path.as_os_str().to_owned();
            file.push(suffix);
            match std::fs::remove_file(file) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
                _ => {}
            }
        }
        Self::init(Connection::open(path)?)
    }

    pub fn in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(db: Connection) -> Result<Self> {
        db.busy_timeout(BUSY)?;
        // SQLite does not wait for other processes when it changes this mode.
        let deadline = Instant::now() + BUSY;
        while let Err(e) = db.execute_batch("PRAGMA journal_mode = WAL; PRAGMA synchronous = OFF;") {
            if e.sqlite_error_code() != Some(ErrorCode::DatabaseBusy) || Instant::now() > deadline {
                return Err(e.into());
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        db.execute_batch(&format!(
            "BEGIN IMMEDIATE; {SCHEMA} PRAGMA user_version = {VERSION}; COMMIT;"
        ))?;
        Ok(Self {
            db,
            ru: Stemmer::create(Algorithm::Russian),
            en: Stemmer::create(Algorithm::English),
        })
    }

    /// Opens the latest packed index from the bucket, or an empty one.
    pub async fn restore(ws: &Workspace, path: &Path) -> Result<Self> {
        if let Some(packed) = ws.latest_index(VERSION).await? {
            // Renamed into place, so another process never opens half a file.
            let dir = path.parent().context("index path has no parent")?;
            let file = tempfile::NamedTempFile::new_in(dir)?;
            std::fs::write(file.path(), zstd::decode_all(Cursor::new(packed))?)?;
            // If another process was first, its index is as good as ours.
            if let Err(e) = file.persist_noclobber(path)
                && e.error.kind() != std::io::ErrorKind::AlreadyExists
            {
                return Err(e.error.into());
            }
        }
        Self::open(path)
    }

    pub fn pack(&self) -> Result<Vec<u8>> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("index.sqlite");
        self.db
            .execute("VACUUM INTO ?1", [path.to_str().context("non UTF-8 path")?])?;
        Ok(zstd::encode_all(std::fs::File::open(path)?, 3)?)
    }

    /// Brings the index up to date with the bucket.
    pub async fn sync(&mut self, ws: &Workspace) -> Result<Synced> {
        self.sync_at(ws, now_ms()).await
    }

    pub async fn sync_at(&mut self, ws: &Workspace, now: u64) -> Result<Synced> {
        // A dropped future leaves its transaction open.
        if !self.db.is_autocommit() {
            self.db.execute_batch("ROLLBACK")?;
        }
        // The lock covers reading the bucket too. Otherwise two processes could
        // write what they read in the opposite order and leave an old page behind.
        self.db.execute_batch("BEGIN IMMEDIATE")?;
        let result = self.sync_locked(ws, now).await;
        self.db
            .execute_batch(if result.is_ok() { "COMMIT" } else { "ROLLBACK" })?;
        result
    }

    /// Takes in a change this process has just written, without reading the bucket. `before` is the
    /// document the change was made to, `None` for a new one. Does nothing and answers false if the
    /// index knows another text: someone else wrote too, and only a sync can put that together.
    pub fn absorb(&mut self, entry: &LogEntry, before: Option<&State>, loaded: &Loaded) -> Result<bool> {
        if !self.db.is_autocommit() {
            self.db.execute_batch("ROLLBACK")?;
        }
        self.db.execute_batch("BEGIN IMMEDIATE")?;
        let result = self.absorb_locked(entry, before, loaded);
        self.db
            .execute_batch(if result.is_ok() { "COMMIT" } else { "ROLLBACK" })?;
        result
    }

    fn absorb_locked(&self, entry: &LogEntry, before: Option<&State>, loaded: &Loaded) -> Result<bool> {
        if self.state(&entry.doc)?.as_ref() != before {
            return Ok(false);
        }
        self.replace(&entry.doc, loaded)?;
        self.mark(std::slice::from_ref(entry))?;
        Ok(true)
    }

    pub fn state(&self, doc: &str) -> Result<Option<State>> {
        let found = self
            .db
            .prepare_cached("SELECT title, body, folder, deleted FROM docs WHERE id = ?1")?
            .query_row([doc], |r| {
                Ok(State {
                    title: r.get(0)?,
                    body: r.get(1)?,
                    folder: r.get(2)?,
                    deleted: r.get(3)?,
                })
            })
            .optional()?;
        Ok(found)
    }

    async fn sync_locked(&mut self, ws: &Workspace, now: u64) -> Result<Synced> {
        let last = self.last_sync()?;
        let tail = last.filter(|last| now.saturating_sub(*last) < LOG_RETENTION_MS - CLOCK_MARGIN_MS);
        let plan = match tail {
            Some(last) => {
                let recent = ws.log(last.saturating_sub(CLOCK_MARGIN_MS)).await?;
                let fresh = self.unseen(&recent)?;
                // Documents need their whole log, not only the new part.
                let log = if fresh.is_empty() {
                    vec![]
                } else {
                    ws.log(0).await?
                };
                let stale = fresh.iter().map(|e| e.doc.clone()).collect();
                Plan {
                    log,
                    fresh,
                    snapshots: None,
                    stale,
                }
            }
            None => {
                let log = ws.log(0).await?; // must precede the snapshot listing
                let snapshots = ws.all_snapshots().await?;
                let fresh = self.unseen(&log)?;
                let mut stale = self.changed(&snapshots)?;
                stale.extend(fresh.iter().map(|e| e.doc.clone()));
                Plan {
                    log,
                    fresh,
                    snapshots: Some(snapshots),
                    stale,
                }
            }
        };

        let (log, snapshots) = (&plan.log, plan.snapshots.as_ref());
        let mut loading = stream::iter(plan.stale.clone())
            .map(|doc| async move {
                let loaded = ws.load_listed(&doc, log, snapshots).await?;
                Ok::<_, anyhow::Error>((doc, loaded))
            })
            .buffer_unordered(PARALLEL);
        while let Some((doc, loaded)) = loading.try_next().await? {
            self.replace(&doc, &loaded)?;
        }
        drop(loading);
        self.finish(&plan.fresh, now)?;
        Ok(Synced {
            docs: plan.stale.len(),
            full: tail.is_none(),
        })
    }

    fn last_sync(&self) -> Result<Option<u64>> {
        let ms: Option<i64> = self
            .db
            .query_row("SELECT value FROM meta WHERE key = 'synced'", [], |r| r.get(0))
            .optional()?;
        Ok(ms.map(|ms| ms as u64))
    }

    fn unseen(&self, entries: &[LogEntry]) -> Result<Vec<LogEntry>> {
        let mut known = self.db.prepare("SELECT 1 FROM seen WHERE entry = ?1")?;
        let mut fresh = vec![];
        for entry in entries {
            if !known.exists([entry_key(entry)])? {
                fresh.push(entry.clone());
            }
        }
        Ok(fresh)
    }

    fn changed(&self, snapshots: &Snapshots) -> Result<HashSet<String>> {
        let mut known = self.db.prepare("SELECT snapshots FROM docs WHERE id = ?1")?;
        let mut stale = HashSet::new();
        for (doc, ids) in snapshots {
            let old: Option<String> = known.query_row([doc], |r| r.get(0)).optional()?;
            if old.as_deref() != Some(&ids.join(",")) {
                stale.insert(doc.clone());
            }
        }
        Ok(stale)
    }

    /// Marks only what decided which pages to reload: later arrivals must look new next time.
    fn finish(&self, fresh: &[LogEntry], now: u64) -> Result<()> {
        self.mark(fresh)?;
        let old = now.saturating_sub(2 * LOG_RETENTION_MS) as i64;
        self.db.execute("DELETE FROM seen WHERE ms < ?1", [old])?;
        self.db
            .execute("INSERT OR REPLACE INTO meta VALUES ('synced', ?1)", [now as i64])?;
        Ok(())
    }

    fn mark(&self, entries: &[LogEntry]) -> Result<()> {
        let mut mark = self.db.prepare("INSERT OR IGNORE INTO seen VALUES (?1, ?2)")?;
        for entry in entries {
            mark.execute(params![entry_key(entry), entry.id.timestamp_ms() as i64])?;
        }
        Ok(())
    }

    fn replace(&self, doc: &str, loaded: &Loaded) -> Result<()> {
        let db = &self.db;
        db.prepare_cached("DELETE FROM fts WHERE rowid IN (SELECT id FROM blocks WHERE doc = ?1)")?
            .execute([doc])?;
        db.prepare_cached("DELETE FROM blocks WHERE doc = ?1")?
            .execute([doc])?;
        db.prepare_cached("DELETE FROM edges WHERE src = ?1")?
            .execute([doc])?;
        db.prepare_cached("DELETE FROM tags WHERE doc = ?1")?
            .execute([doc])?;

        let deleted = loaded.doc.is_deleted();
        let title = loaded.doc.title();
        let body = if deleted { String::new() } else { loaded.doc.body() };
        // Deleted pages keep a row, so a full sync does not load them again.
        db.prepare_cached("INSERT OR REPLACE INTO docs VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)")?
            .execute(params![
                doc,
                title,
                key(&title),
                body,
                deleted,
                loaded.snapshots.join(","),
                loaded.doc.folder()
            ])?;
        if deleted {
            return Ok(());
        }

        let blocks = recall_core::blocks(&body);
        for (n, block) in blocks.iter().enumerate() {
            db.prepare_cached(
                "INSERT INTO blocks(doc, pos, heading, path, start, end) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            )?
            .execute(params![
                doc,
                n as i64 + 1,
                block.heading,
                block.path,
                block.range.start as i64,
                block.range.end as i64
            ])?;
            // A heading is found through the blocks under it, unless there are none.
            let empty = blocks.get(n + 1).is_none_or(|next| next.heading > 0);
            if block.heading == 0 || empty {
                self.index_text(
                    db.last_insert_rowid(),
                    &format!("{title} {}", block.path),
                    &block.text,
                )?;
            }
        }
        if blocks.is_empty() {
            db.execute(
                "INSERT INTO blocks(doc, pos, heading, path, start, end) VALUES (?1, 0, 0, '', 0, 0)",
                [doc],
            )?;
            self.index_text(db.last_insert_rowid(), &title, "")?;
        }
        for link in recall_core::links(&body) {
            db.prepare_cached("INSERT OR IGNORE INTO edges VALUES (?1, ?2, ?3, ?4)")?
                .execute(params![doc, link.relation, link.target, key(&link.target)])?;
        }
        for tag in recall_core::tags(&body) {
            db.prepare_cached("INSERT OR IGNORE INTO tags VALUES (?1, ?2, ?3)")?
                .execute(params![doc, key(&tag), tag])?;
        }
        Ok(())
    }

    fn index_text(&self, row: i64, path: &str, text: &str) -> Result<()> {
        self.db
            .prepare_cached("INSERT INTO fts(rowid, path, text) VALUES (?1, ?2, ?3)")?
            .execute(params![
                row,
                self.stems(path).join(" "),
                self.stems(text).join(" ")
            ])?;
        Ok(())
    }

    /// Words reduced to their stems, in order.
    pub fn stems(&self, text: &str) -> Vec<String> {
        text.to_lowercase()
            .replace('ё', "е")
            .split(|c: char| !c.is_alphanumeric())
            .filter(|word| !word.is_empty())
            .map(|word| {
                let russian = word.chars().any(|c| ('а'..='я').contains(&c));
                if russian { &self.ru } else { &self.en }.stem(word).into_owned()
            })
            .collect()
    }

    /// Blocks with all the words first, then blocks with some of them.
    pub fn search(&self, query: &str, limit: usize) -> Result<Vec<Hit>> {
        self.search_in(None, query, false, limit)
    }

    /// The same among these pages only. While a person is `typing`, the last word may be unfinished.
    pub fn search_in(
        &self,
        docs: Option<&[Listed]>,
        query: &str,
        typing: bool,
        limit: usize,
    ) -> Result<Vec<Hit>> {
        let docs = docs.map(|docs| {
            let ids: Vec<_> = docs.iter().map(|doc| format!("\"{}\"", doc.id)).collect();
            format!("[{}]", ids.join(","))
        });
        let mut terms: Vec<_> = self
            .stems(query)
            .iter()
            .map(|stem| format!("\"{stem}\""))
            .collect();
        if let (true, Some(last), Some(start)) = (typing, terms.last_mut(), unfinished(query)) {
            *last = format!("({last} OR \"{start}\"*)");
        }
        terms.sort();
        terms.dedup();
        if terms.is_empty() {
            return Ok(vec![]);
        }
        let mut hits = self.matching(docs.as_deref(), &terms.join(" AND "), limit)?;
        if hits.len() < limit && terms.len() > 1 {
            for hit in self.matching(docs.as_deref(), &terms.join(" OR "), limit)? {
                if hits.len() < limit && !hits.contains(&hit) {
                    hits.push(hit);
                }
            }
        }
        Ok(hits)
    }

    fn matching(&self, docs: Option<&str>, expression: &str, limit: usize) -> Result<Vec<Hit>> {
        let mut query = self.db.prepare_cached(
            "SELECT b.doc, d.title, b.pos, b.path, d.body, b.start, b.end
             FROM (SELECT rowid, bm25(fts, 2.0, 1.0) AS score FROM fts WHERE fts MATCH ?1
                   AND (?3 IS NULL OR rowid IN (
                     SELECT id FROM blocks WHERE doc IN (SELECT value FROM json_each(?3))))
                   ORDER BY score LIMIT ?2) f
             JOIN blocks b ON b.id = f.rowid JOIN docs d ON d.id = b.doc ORDER BY f.score",
        )?;
        let rows = query.query_map(params![expression, limit as i64, docs], |r| {
            let body: String = r.get(4)?;
            let (start, end): (i64, i64) = (r.get(5)?, r.get(6)?);
            Ok(Hit {
                doc: r.get(0)?,
                title: r.get(1)?,
                pos: r.get::<_, i64>(2)? as usize,
                path: r.get(3)?,
                text: body[start as usize..end as usize].to_owned(),
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Pages with this id or title. Several pages may share a title.
    pub fn find(&self, id_or_title: &str) -> Result<Vec<Page>> {
        let mut query = self.db.prepare_cached(
            "SELECT id, title, body, folder FROM docs WHERE NOT deleted AND (id = ?1 OR key = ?2) ORDER BY id <> ?1, id",
        )?;
        let rows = query.query_map(params![id_or_title, key(id_or_title)], |r| {
            Ok(Page {
                id: r.get(0)?,
                title: r.get(1)?,
                body: r.get(2)?,
                folder: r.get(3)?,
            })
        })?;
        let mut pages: Vec<_> = rows.collect::<rusqlite::Result<_>>()?;
        if pages.first().is_some_and(|p| p.id == id_or_title) {
            pages.truncate(1);
        }
        Ok(pages)
    }

    pub fn places(&self, doc: &str) -> Result<Vec<Place>> {
        let mut query = self.db.prepare_cached(
            "SELECT pos, heading, start, end FROM blocks WHERE doc = ?1 AND pos > 0 ORDER BY pos",
        )?;
        let rows = query.query_map([doc], |r| {
            Ok(Place {
                pos: r.get::<_, i64>(0)? as usize,
                heading: r.get(1)?,
                range: r.get::<_, i64>(2)? as usize..r.get::<_, i64>(3)? as usize,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// All pages, by title.
    pub fn pages(&self) -> Result<Vec<Listed>> {
        // Names of tags have no spaces.
        let mut query = self.db.prepare(
            "SELECT id, title, folder, (SELECT group_concat(name, ' ') FROM tags WHERE doc = id)
             FROM docs WHERE NOT deleted ORDER BY key, id",
        )?;
        let rows = query.query_map([], |r| {
            let tags: Option<String> = r.get(3)?;
            Ok(Listed {
                id: r.get(0)?,
                title: r.get(1)?,
                folder: r.get(2)?,
                tags: tags.map_or(vec![], |tags| tags.split(' ').map(Into::into).collect()),
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Links from the page and to it.
    pub fn edges(&self, doc: &str) -> Result<Vec<Edge>> {
        let mut query = self.db.prepare_cached(
            "SELECT 1, e.relation, COALESCE(d.title, e.target), d.id
             FROM edges e LEFT JOIN docs d ON d.key = e.key AND NOT d.deleted WHERE e.src = ?1
             UNION ALL
             SELECT 0, e.relation, s.title, s.id
             FROM docs t JOIN edges e ON e.key = t.key JOIN docs s ON s.id = e.src
             WHERE t.id = ?1 AND s.id <> ?1
             ORDER BY 1 DESC, 2, 3, 4",
        )?;
        let rows = query.query_map([doc], |r| {
            Ok(Edge {
                outgoing: r.get(0)?,
                relation: r.get(1)?,
                title: r.get(2)?,
                id: r.get(3)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Links of all pages, for a map of the project.
    pub fn all_edges(&self) -> Result<Vec<Arrow>> {
        let mut query = self.db.prepare(
            "SELECT e.src, d.id, COALESCE(d.title, e.target), e.relation
             FROM edges e JOIN docs s ON s.id = e.src AND NOT s.deleted
             LEFT JOIN docs d ON d.key = e.key AND NOT d.deleted
             WHERE d.id IS NULL OR d.id <> e.src",
        )?;
        let rows = query.query_map([], |r| {
            Ok(Arrow {
                from: r.get(0)?,
                to: r.get(1)?,
                title: r.get(2)?,
                relation: r.get(3)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Nearest pages over links in either direction with their distance, at most `limit`.
    pub fn neighbors(&self, doc: &str, depth: usize, limit: usize) -> Result<Vec<(String, usize)>> {
        let mut distance = HashMap::from([(doc.to_owned(), 0)]);
        let mut found = vec![(doc.to_owned(), 0)];
        let mut next = 0;
        while next < found.len() && found.len() <= limit {
            let (id, far) = found[next].clone();
            next += 1;
            if far == depth {
                break;
            }
            for id in self.edges(&id)?.into_iter().filter_map(|e| e.id) {
                if found.len() <= limit && distance.insert(id.clone(), far + 1).is_none() {
                    found.push((id, far + 1));
                }
            }
        }
        found.remove(0);
        Ok(found)
    }

    pub fn doc_count(&self) -> Result<u64> {
        let count: i64 = self
            .db
            .query_row("SELECT COUNT(*) FROM docs WHERE NOT deleted", [], |r| r.get(0))?;
        Ok(count as u64)
    }
}

/// Titles are compared without case.
fn key(title: &str) -> String {
    title.trim().to_lowercase()
}

fn entry_key(entry: &LogEntry) -> String {
    format!("{}-{}", entry.id, entry.doc)
}
