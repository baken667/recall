//! Documents in an S3 bucket, without a database.
//!
//! ```text
//! ws/{ws}/log/{ulid}-{doc}    updates of every document, append only
//! ws/{ws}/docs/{doc}/{ulid}   snapshots
//! ws/{ws}/log/{ulid}-{doc}-n  notice: the page changed, but its updates are in a snapshot
//! ws/{ws}/titles/{hash}/{n}  which document took a title, against duplicates
//! ws/{ws}/index/{v}/{ulid}    packed search index, by index schema version
//! ```
//!
//! Every write gets a unique key, so writers never overwrite each other.
//! Readers list the log BEFORE snapshots: compaction writes the snapshot before
//! deleting log entries, so whatever is gone from the log is in a snapshot.

pub mod journal;
mod projects;
mod system;
pub use projects::{Deleted, Project, Projects};
pub use system::System;

use std::{
    collections::{BTreeMap, HashMap},
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result, bail, ensure};
use bytes::Bytes;
use futures::{StreamExt, TryStreamExt, stream};
use object_store::{Error, ObjectStore, ObjectStoreExt, PutMode, PutOptions, path::Path};
use recall_core::Doc;
use ulid::Ulid;

const MAX_RETRIES: usize = 10;
const PARALLEL: usize = 64;

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LogEntry {
    pub id: Ulid,
    pub doc: String,
    /// Carries no data, only tells indexes to reload the document.
    pub notice: bool,
}

/// Snapshot ids by document.
pub type Snapshots = HashMap<String, Vec<String>>;

pub struct Loaded {
    pub doc: Doc,
    pub snapshots: Vec<String>,
    /// Updates not folded into a snapshot yet.
    pub updates: usize,
}

fn count_updates(doc: &str, log: &[LogEntry]) -> usize {
    log.iter().filter(|e| e.doc == doc && !e.notice).count()
}

/// When a document is worth compacting.
#[derive(Clone, Copy, Debug)]
pub struct Policy {
    /// It has updates older than this moment...
    pub before_ms: u64,
    /// ...or at least this many updates of any age.
    pub max_updates: usize,
}

#[derive(Debug, Default, PartialEq)]
pub struct Compacted {
    pub docs: usize,
    pub entries: usize,
    /// Documents left alone because an update they depend on is not there yet.
    pub skipped: usize,
}

#[derive(Clone)]
pub struct Workspace {
    store: Arc<dyn ObjectStore>,
    root: String,
}

impl Workspace {
    pub fn new(store: Arc<dyn ObjectStore>, id: &str) -> Self {
        Self {
            store,
            root: format!("ws/{id}"),
        }
    }

    fn path(&self, rest: &str) -> Path {
        Path::from(format!("{}/{rest}", self.root))
    }

    async fn put(&self, rest: &str, data: Vec<u8>) -> Result<()> {
        self.store.put(&self.path(rest), data.into()).await?;
        Ok(())
    }

    /// `None` if the object does not exist (for example, it was just compacted).
    async fn get(&self, rest: &str) -> Result<Option<Bytes>> {
        match self.store.get(&self.path(rest)).await {
            Ok(found) => match found.bytes().await {
                Ok(data) => Ok(Some(data)),
                Err(Error::NotFound { .. }) => Ok(None),
                Err(e) => Err(e.into()),
            },
            Err(Error::NotFound { .. }) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    async fn delete(&self, rest: Vec<String>) -> Result<()> {
        let paths: Vec<_> = rest.iter().map(|r| Ok(self.path(r))).collect();
        let mut results = self.store.delete_stream(stream::iter(paths).boxed());
        while let Some(result) = results.next().await {
            match result {
                Ok(_) | Err(Error::NotFound { .. }) => {}
                Err(e) => return Err(e.into()),
            }
        }
        Ok(())
    }

    /// Creates an object only if it is absent; returns false if someone was first.
    /// This is what one-time invites rely on.
    pub async fn create_once(&self, rest: &str, data: Vec<u8>) -> Result<bool> {
        let options = PutOptions::from(PutMode::Create);
        match self.store.put_opts(&self.path(rest), data.into(), options).await {
            Ok(_) => Ok(true),
            Err(Error::AlreadyExists { .. } | Error::Precondition { .. }) => Ok(false),
            Err(e) => Err(e.into()),
        }
    }

    /// Reserves `key` for document `id`; returns the id that holds it, ours or an earlier one.
    /// `attempt` lets a key be reserved again after its document is gone.
    pub async fn claim_title(&self, key: &str, attempt: usize, id: &str) -> Result<String> {
        // FNV-1a: must give the same name in every version of Recall.
        // A collision is harmless, callers compare titles.
        let hash = key.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        });
        let path = format!("titles/{hash:016x}/{attempt}");
        if self.create_once(&path, id.into()).await? {
            return Ok(id.to_owned());
        }
        let holder = self
            .get(&path)
            .await?
            .context("a title reservation disappeared")?;
        Ok(String::from_utf8(holder.to_vec())?)
    }

    /// False for an id that was reserved but not written yet.
    pub async fn exists(&self, doc: &str) -> Result<bool> {
        let logged = self.log(0).await?.iter().any(|e| e.doc == doc && !e.notice);
        Ok(logged || !self.snapshots_of(doc).await?.is_empty())
    }

    /// Returns once the update is durable in the bucket.
    pub async fn append(&self, doc: &str, update: Vec<u8>) -> Result<LogEntry> {
        check_id(doc)?;
        self.append_entry(doc, false, update).await
    }

    async fn append_entry(&self, doc: &str, notice: bool, data: Vec<u8>) -> Result<LogEntry> {
        let entry = LogEntry {
            id: Ulid::generate(),
            doc: doc.to_owned(),
            notice,
        };
        self.put(&log_key(&entry), data).await?;
        Ok(entry)
    }

    pub async fn put_snapshot(&self, doc: &str, snapshot: Vec<u8>) -> Result<String> {
        check_id(doc)?;
        let id = Ulid::generate().to_string();
        self.put(&format!("docs/{doc}/{id}"), snapshot).await?;
        Ok(id)
    }

    /// Log entries created at or after `from_ms`, oldest first.
    pub async fn log(&self, from_ms: u64) -> Result<Vec<LogEntry>> {
        let prefix = self.path("log");
        let offset = self.path(&format!("log/{}", Ulid::from_parts(from_ms, 0)));
        let objects = self.store.list_with_offset(Some(&prefix), &offset);
        let mut entries: Vec<_> = objects
            .map(|object| {
                let path = object?.location;
                let name = path.filename().context("empty log key")?;
                let (id, doc) = name.split_once('-').context("malformed log key")?;
                let (doc, notice) = doc.strip_suffix("-n").map_or((doc, false), |doc| (doc, true));
                Ok::<_, anyhow::Error>(LogEntry {
                    id: Ulid::from_string(id)?,
                    doc: doc.to_owned(),
                    notice,
                })
            })
            .try_collect()
            .await?;
        entries.sort();
        Ok(entries)
    }

    pub async fn all_snapshots(&self) -> Result<Snapshots> {
        self.snapshots_under("docs").await
    }

    async fn snapshots_under(&self, rest: &str) -> Result<Snapshots> {
        let mut found = Snapshots::new();
        let mut objects = self.store.list(Some(&self.path(rest)));
        while let Some(object) = objects.try_next().await? {
            let parts: Vec<_> = object.location.parts().collect();
            let [.., doc, id] = parts.as_slice() else {
                bail!("malformed snapshot key")
            };
            found
                .entry(doc.as_ref().to_owned())
                .or_default()
                .push(id.as_ref().to_owned());
        }
        found.values_mut().for_each(|ids| ids.sort());
        Ok(found)
    }

    async fn snapshots_of(&self, doc: &str) -> Result<Vec<String>> {
        Ok(self
            .snapshots_under(&format!("docs/{doc}"))
            .await?
            .remove(doc)
            .unwrap_or_default())
    }

    /// `None` if any part has disappeared since it was listed.
    async fn fetch(&self, keys: Vec<String>) -> Result<Option<Vec<Vec<u8>>>> {
        let parts: Vec<Option<Vec<u8>>> = stream::iter(keys)
            .map(|key| async move { self.get(&key).await })
            .buffered(16)
            .map_ok(|part| part.map(|data| data.to_vec()))
            .try_collect()
            .await?;
        Ok(parts.into_iter().collect())
    }

    async fn assemble(&self, doc: &str, entries: &[LogEntry], snaps: &[String]) -> Result<Option<Doc>> {
        let keys = snaps
            .iter()
            .map(|id| format!("docs/{doc}/{id}"))
            .chain(entries.iter().filter(|e| e.doc == doc && !e.notice).map(log_key))
            .collect();
        match self.fetch(keys).await? {
            Some(parts) => Ok(Some(Doc::from_parts(&parts)?)),
            None => Ok(None),
        }
    }

    pub async fn load(&self, doc: &str) -> Result<Loaded> {
        for _ in 0..MAX_RETRIES {
            let log = self.log(0).await?; // must precede the snapshot listing
            let snapshots = self.snapshots_of(doc).await?;
            if let Some(found) = self.assemble(doc, &log, &snapshots).await? {
                return Ok(Loaded {
                    doc: found,
                    snapshots,
                    updates: count_updates(doc, &log),
                });
            }
        }
        bail!("document {doc} kept changing while it was being read")
    }

    /// Loads using a log listing made earlier and, if given, a snapshot listing
    /// made after it. Falls back to a fresh read if something was compacted.
    pub async fn load_listed(
        &self,
        doc: &str,
        log: &[LogEntry],
        snaps: Option<&Snapshots>,
    ) -> Result<Loaded> {
        let snapshots = match snaps {
            Some(all) => all.get(doc).cloned().unwrap_or_default(),
            None => self.snapshots_of(doc).await?,
        };
        match self.assemble(doc, log, &snapshots).await? {
            Some(found) => Ok(Loaded {
                doc: found,
                snapshots,
                updates: count_updates(doc, log),
            }),
            None => self.load(doc).await,
        }
    }

    /// Folds updates into snapshots.
    /// Safe to run from several processes at once: each deletes only what it merged.
    pub async fn compact(&self, policy: Policy) -> Result<Compacted> {
        let mut by_doc = BTreeMap::<String, Vec<LogEntry>>::new();
        for entry in self.log(0).await? {
            by_doc.entry(entry.doc.clone()).or_default().push(entry);
        }
        stream::iter(by_doc)
            .map(|(doc, entries)| async move { self.compact_doc(&doc, entries, policy).await })
            .buffer_unordered(PARALLEL)
            .try_fold(Compacted::default(), |total, one| async move {
                Ok(Compacted {
                    docs: total.docs + one.docs,
                    entries: total.entries + one.entries,
                    skipped: total.skipped + one.skipped,
                })
            })
            .await
    }

    /// Same as [`Self::compact`] for one document.
    pub async fn compact_one(&self, doc: &str, policy: Policy) -> Result<Compacted> {
        let entries = self.log(0).await?.into_iter().filter(|e| e.doc == doc).collect();
        self.compact_doc(doc, entries, policy).await
    }

    async fn compact_doc(&self, doc: &str, entries: Vec<LogEntry>, policy: Policy) -> Result<Compacted> {
        let is_old = |e: &&LogEntry| e.id.timestamp_ms() < policy.before_ms;
        let (notices, updates): (Vec<_>, Vec<_>) = entries.into_iter().partition(|e| e.notice);
        let mut stale: Vec<_> = notices.iter().filter(is_old).map(log_key).collect();

        let mut done = Compacted::default();
        if updates.len() >= policy.max_updates.max(1) || updates.iter().any(|e| is_old(&e)) {
            let old = self.snapshots_of(doc).await?;
            match self.assemble(doc, &updates, &old).await? {
                Some(merged) if !merged.is_incomplete() => {
                    self.put_snapshot(doc, merged.snapshot()?).await?;
                    // Indexes follow the log. If recent updates vanish from it,
                    // an index that has not seen them needs another sign.
                    if !updates.iter().all(|e| is_old(&e)) {
                        self.append_entry(doc, true, vec![]).await?;
                    }
                    done.docs = 1;
                    done.entries = updates.len();
                    stale.extend(updates.iter().map(log_key));
                    stale.extend(old.iter().map(|id| format!("docs/{doc}/{id}")));
                }
                // A missing part means another compaction is handling this document.
                _ => done.skipped = 1,
            }
        }
        if !stale.is_empty() {
            self.delete(stale).await?;
        }
        Ok(done)
    }

    /// Files are named by their content, so the same file is stored once.
    pub async fn put_blob(&self, name: &str, data: Bytes) -> Result<()> {
        check_file_name(name)?;
        self.store
            .put(&self.path(&format!("blobs/{name}")), data.into())
            .await?;
        Ok(())
    }

    pub async fn blob(&self, name: &str) -> Result<Option<Bytes>> {
        check_file_name(name)?;
        self.get(&format!("blobs/{name}")).await
    }

    /// Folders that exist on their own. Others exist because a page is in them.
    pub async fn folders(&self) -> Result<Vec<String>> {
        let prefix = self.path("folders");
        let objects: Vec<_> = self.store.list(Some(&prefix)).try_collect().await?;
        let names = objects.iter().filter_map(|o| o.location.filename());
        let keys: Vec<_> = names.map(|name| format!("folders/{name}")).collect();
        stream::iter(keys)
            .map(|key| async move { self.get(&key).await })
            .buffer_unordered(16)
            .try_filter_map(|data| async { Ok(data) })
            .map(|data| Ok(String::from_utf8(data?.to_vec())?))
            .try_collect()
            .await
    }

    pub async fn put_folder(&self, path: &str) -> Result<()> {
        self.put(&folder_key(path), path.into()).await
    }

    pub async fn remove_folder(&self, path: &str) -> Result<()> {
        self.delete(vec![folder_key(path)]).await
    }

    /// Stores a packed index and removes the previous ones.
    pub async fn put_index(&self, version: u32, data: Vec<u8>) -> Result<()> {
        let old = self.indexes(version).await?;
        self.put(&format!("index/{version}/{}", Ulid::generate()), data)
            .await?;
        self.delete(old).await
    }

    async fn indexes(&self, version: u32) -> Result<Vec<String>> {
        let prefix = self.path(&format!("index/{version}"));
        let objects: Vec<_> = self.store.list(Some(&prefix)).try_collect().await?;
        let mut keys: Vec<_> = objects
            .iter()
            .filter_map(|o| Some(format!("index/{version}/{}", o.location.filename()?)))
            .collect();
        keys.sort();
        Ok(keys)
    }

    pub async fn latest_index(&self, version: u32) -> Result<Option<Bytes>> {
        match self.indexes(version).await?.last() {
            Some(key) => self.get(key).await,
            None => Ok(None),
        }
    }
}

/// The path itself may be too long for a file name. Must never change.
fn folder_key(path: &str) -> String {
    let hash = path
        .bytes()
        .fold(0x6c62_272e_07bb_0142_62b8_2175_6295_c58d_u128, |hash, byte| {
            (hash ^ u128::from(byte)).wrapping_mul(0x0000_0000_0100_0000_0000_0000_0000_013b)
        });
    format!("folders/{hash:032x}")
}

/// Layout version of the whole bucket.
const FORMAT: u64 = 1;
const FORMAT_FILE: &str = "recall.json";

/// Refuses a bucket written by a newer Recall; marks a new one.
pub async fn check_format(store: &dyn ObjectStore) -> Result<()> {
    let path = Path::from(FORMAT_FILE);
    let data = match store.get(&path).await {
        Ok(found) => found.bytes().await?,
        Err(Error::NotFound { .. }) => {
            store
                .put(&path, format!("{{\"format\":{FORMAT}}}\n").into())
                .await?;
            return Ok(());
        }
        Err(e) => return Err(e).context("cannot read the storage"),
    };
    let json: serde_json::Value = serde_json::from_slice(&data).context("recall.json is damaged")?;
    match json["format"].as_u64() {
        Some(FORMAT) => Ok(()),
        Some(newer) if newer > FORMAT => bail!("storage format {newer} needs a newer version of Recall"),
        _ => bail!("recall.json has no valid format number"),
    }
}

/// Checks on throwaway objects that a storage does what Recall relies on.
pub async fn doctor(store: Arc<dyn ObjectStore>) -> Vec<(&'static str, Result<()>)> {
    let ws = Workspace::new(store, &format!("doctor{}", Ulid::generate()));
    let listing = async {
        for id in ["a", "b", "c"] {
            ws.put(
                &format!("log/{}-{id}", Ulid::from_parts(id.as_bytes()[0].into(), 0)),
                vec![1],
            )
            .await?;
        }
        let found = ws.log(u64::from(b'b')).await?;
        ensure!(
            found.iter().map(|e| e.doc.as_str()).eq(["b", "c"]),
            "wrong objects listed: {found:?}"
        );
        Ok(())
    };
    let once = async {
        ensure!(
            ws.create_once("once", vec![1]).await?,
            "a new object was reported as existing"
        );
        ensure!(
            !ws.create_once("once", vec![2]).await?,
            "an existing object was overwritten"
        );
        Ok(())
    };
    let (listing, once) = (listing.await, once.await);
    let cleanup = async {
        let keys = ws
            .log(0)
            .await?
            .iter()
            .map(log_key)
            .chain(["once".to_owned()])
            .collect();
        ws.delete(keys).await?;
        ensure!(ws.log(0).await?.is_empty(), "deleted objects are still listed");
        Ok(())
    };
    vec![
        ("write and list in order", listing),
        ("conditional create", once),
        ("delete", cleanup.await),
    ]
}

fn log_key(entry: &LogEntry) -> String {
    let suffix = if entry.notice { "-n" } else { "" };
    format!("log/{}-{}{suffix}", entry.id, entry.doc)
}

/// Letters and digits with one extension.
fn check_file_name(name: &str) -> Result<()> {
    let plain = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_alphanumeric());
    ensure!(
        name.split_once('.')
            .is_some_and(|(stem, ext)| plain(stem) && plain(ext)),
        "invalid file name"
    );
    Ok(())
}

fn check_id(doc: &str) -> Result<()> {
    if doc.is_empty() || !doc.bytes().all(|b| b.is_ascii_alphanumeric()) {
        bail!("invalid document id: {doc:?}");
    }
    Ok(())
}
