//! Who did what and when: `sys/journal/{period}/{ulid}`, one small record per action.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use anyhow::Result;
use futures::{StreamExt, TryStreamExt, stream};
use object_store::{ObjectStore, ObjectStoreExt, path::Path};
use serde::{Deserialize, Serialize};
use ulid::{Generator, Ulid};

use crate::now_ms;

const ROOT: &str = "sys/journal";
/// Records are grouped by month, so the latest are found without listing all of them.
const PERIOD_MS: u64 = 30 * 24 * 3600 * 1000;
const KEEP_PERIODS: u64 = 12;
/// Saving happens after every pause in typing. One record covers this much of it.
const SAME_EDIT: Duration = Duration::from_secs(10 * 60);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    /// A signed-in person in the web interface.
    User,
    /// Someone with a shared link.
    Link,
    /// The `recall` command.
    Cli,
    /// An AI through MCP.
    Mcp,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Who {
    pub source: Source,
    pub name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    PageCreated,
    PageEdited,
    PageRenamed,
    PageDeleted,
    PageMoved,
    FolderCreated,
    FolderMoved,
    TagRenamed,
    FolderDeleted,
    PagesImported,
    ProjectCreated,
    ProjectRenamed,
    ProjectDeleted,
    ProjectRestored,
    ProjectExported,
    ProjectImported,
    AccessChanged,
    LinkCreated,
    LinkRemoved,
    Invited,
    InviteRemoved,
    Joined,
    RoleChanged,
    Blocked,
    Unblocked,
}

impl Action {
    /// About accounts rather than pages.
    pub fn is_private(self) -> bool {
        use Action::*;
        matches!(
            self,
            Invited | InviteRemoved | Joined | RoleChanged | Blocked | Unblocked
        )
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub who: Who,
    pub action: Action,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    /// Id of the page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<String>,
    /// What it was about: a title at that time, a name, an email.
    #[serde(default)]
    pub subject: String,
    /// The old title or the new role.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Record {
    /// Pass the last one to get older records.
    pub id: String,
    pub at_ms: u64,
    #[serde(flatten)]
    pub entry: Entry,
}

type Edit = (Who, Option<String>, Option<String>);

/// Grows even within one millisecond, so records of one process stay in order.
fn next_id() -> Ulid {
    static IDS: Mutex<Generator> = Mutex::new(Generator::new());
    let mut ids = IDS.lock().unwrap_or_else(|broken| broken.into_inner());
    ids.generate()
        .unwrap_or_else(|overflow| overflow.commit_overflow_increment())
}

#[derive(Clone)]
pub struct Journal {
    store: Arc<dyn ObjectStore>,
    edits: Arc<Mutex<HashMap<Edit, Instant>>>,
}

fn period(ms: u64) -> String {
    format!("{:05}", ms / PERIOD_MS)
}

impl Journal {
    pub fn new(store: Arc<dyn ObjectStore>) -> Self {
        Self {
            store,
            edits: Arc::default(),
        }
    }

    pub async fn add(&self, entry: Entry) -> Result<()> {
        let edit = (entry.who.clone(), entry.project.clone(), entry.page.clone());
        let is_edit = entry.action == Action::PageEdited;
        if is_edit {
            let mut edits = self.edits.lock().expect("no panics under this lock");
            edits.retain(|_, at| at.elapsed() < SAME_EDIT);
            if edits.contains_key(&edit) {
                return Ok(());
            }
            edits.insert(edit.clone(), Instant::now());
        }
        let id = next_id();
        let path = Path::from(format!("{ROOT}/{}/{id}", period(id.timestamp_ms())));
        let result = self.store.put(&path, serde_json::to_vec(&entry)?.into()).await;
        if result.is_err() && is_edit {
            self.edits
                .lock()
                .expect("no panics under this lock")
                .remove(&edit);
        }
        result?;
        Ok(())
    }

    async fn periods(&self) -> Result<Vec<String>> {
        let found = self.store.list_with_delimiter(Some(&Path::from(ROOT))).await?;
        let mut periods: Vec<_> = found
            .common_prefixes
            .iter()
            .filter_map(|path| path.filename().map(str::to_owned))
            .collect();
        periods.sort();
        Ok(periods)
    }

    async fn ids(&self, period: &str) -> Result<Vec<Ulid>> {
        self.store
            .list(Some(&Path::from(format!("{ROOT}/{period}"))))
            .map_ok(|object| {
                object
                    .location
                    .filename()
                    .and_then(|name| name.parse::<Ulid>().ok())
            })
            .try_filter_map(|id| async move { Ok(id) })
            .try_collect()
            .await
            .map_err(Into::into)
    }

    /// The latest records first.
    pub async fn list(&self, before: Option<&str>, limit: usize) -> Result<Vec<Record>> {
        let before: Option<Ulid> = before.map(str::parse).transpose()?;
        let mut ids = vec![];
        for period in self.periods().await?.iter().rev() {
            if before.is_some_and(|id| *period > self::period(id.timestamp_ms())) {
                continue;
            }
            let mut found = self.ids(period).await?;
            found.retain(|id| before.is_none_or(|before| *id < before));
            found.sort_by(|a, b| b.cmp(a));
            ids.extend(found);
            if ids.len() >= limit {
                break;
            }
        }
        ids.truncate(limit);
        let records: Vec<Option<Record>> = stream::iter(ids)
            .map(|id| async move {
                let at_ms = id.timestamp_ms();
                let path = Path::from(format!("{ROOT}/{}/{id}", period(at_ms)));
                let data = self.store.get(&path).await?.bytes().await?;
                // A newer version may have written an action this one does not know.
                let entry = serde_json::from_slice(&data).ok();
                anyhow::Ok(entry.map(|entry| Record {
                    id: id.to_string(),
                    at_ms,
                    entry,
                }))
            })
            .buffered(16)
            .try_collect()
            .await?;
        Ok(records.into_iter().flatten().collect())
    }

    /// Removes records older than about a year.
    pub async fn trim(&self) -> Result<()> {
        let oldest = period(now_ms().saturating_sub(KEEP_PERIODS * PERIOD_MS));
        for period in self.periods().await?.iter().filter(|p| **p < oldest) {
            for id in self.ids(period).await? {
                self.store
                    .delete(&Path::from(format!("{ROOT}/{period}/{id}")))
                    .await?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use object_store::memory::InMemory;

    use super::*;

    fn entry(action: Action, page: &str) -> Entry {
        Entry {
            who: Who {
                source: Source::User,
                name: "Anna".into(),
            },
            action,
            project: Some("main".into()),
            page: Some(page.into()),
            subject: page.into(),
            detail: None,
        }
    }

    #[tokio::test]
    async fn newest_first_in_pages_across_months() {
        let store: Arc<dyn ObjectStore> = Arc::new(InMemory::new());
        let journal = Journal::new(store.clone());
        let now = now_ms();
        for (n, age) in [0, 1, 2, 5, 400].into_iter().enumerate() {
            let id = Ulid::from_parts(now - age * 24 * 3600 * 1000 * 10, n as u128);
            let path = Path::from(format!("{ROOT}/{}/{id}", period(id.timestamp_ms())));
            let data = serde_json::to_vec(&entry(Action::PageCreated, &n.to_string())).unwrap();
            store.put(&path, data.into()).await.unwrap();
        }
        let pages = |records: &[Record]| {
            records
                .iter()
                .map(|r| r.entry.subject.clone())
                .collect::<Vec<_>>()
        };
        let first = journal.list(None, 3).await.unwrap();
        assert_eq!(pages(&first), ["0", "1", "2"]);
        let rest = journal.list(Some(&first[2].id), 3).await.unwrap();
        assert_eq!(pages(&rest), ["3", "4"]);
        journal.trim().await.unwrap();
        assert_eq!(journal.list(None, 10).await.unwrap().len(), 4);
    }

    #[tokio::test]
    async fn a_series_of_edits_is_one_record() {
        let journal = Journal::new(Arc::new(InMemory::new()));
        for page in ["a", "a", "b", "a"] {
            journal.add(entry(Action::PageEdited, page)).await.unwrap();
        }
        journal.add(entry(Action::PageDeleted, "a")).await.unwrap();
        assert_eq!(journal.list(None, 10).await.unwrap().len(), 3);
    }
}
