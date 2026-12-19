//! Separate knowledge bases in one storage. A project exists as soon as it has pages,
//! a record in `sys/projects` only gives it a name.

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

use anyhow::{Context, Result, ensure};
use futures::{StreamExt, TryStreamExt};
use object_store::{ObjectStore, path::Path};
use serde::{Deserialize, Serialize};

use crate::{System, now_ms};

/// How long a deleted project can be restored.
pub const KEEP_DELETED_MS: u64 = 30 * 24 * 3600 * 1000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Project {
    /// A part of the address. Never changes.
    pub id: String,
    pub name: String,
    /// Ids of people who may open it. `None` means everyone with an account.
    /// Administrators may always.
    #[serde(skip)]
    pub members: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Deleted {
    pub id: String,
    pub name: String,
    /// The last moment it can be restored.
    pub until_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Record {
    name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    members: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    deleted_ms: Option<u64>,
    /// Its data is gone. The record stays, so that old links and caches never meet a new
    /// project with the same id.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    purged: bool,
}

impl Record {
    fn new(name: &str) -> Self {
        Self {
            name: name.into(),
            members: None,
            deleted_ms: None,
            purged: false,
        }
    }

    fn until_ms(&self) -> Option<u64> {
        self.deleted_ms.map(|at| at + KEEP_DELETED_MS)
    }
}

#[derive(Clone)]
pub struct Projects {
    store: Arc<dyn ObjectStore>,
    system: System,
    /// Exists even while it is empty, and cannot be deleted.
    default: String,
}

impl Projects {
    pub fn new(store: Arc<dyn ObjectStore>, default: &str) -> Self {
        Self {
            system: System::new(store.clone()),
            store,
            default: default.into(),
        }
    }

    pub fn default_id(&self) -> &str {
        &self.default
    }

    /// All records, deleted ones too.
    async fn records(&self) -> Result<BTreeMap<String, Record>> {
        let mut records: BTreeMap<String, Record> = self.system.list("projects").await?.into_iter().collect();
        let used = self.store.list_with_delimiter(Some(&Path::from("ws"))).await?;
        let used = used.common_prefixes.iter().filter_map(|path| path.filename());
        for id in used.chain([self.default.as_str()]) {
            records.entry(id.to_owned()).or_insert_with(|| Record::new(id));
        }
        Ok(records)
    }

    pub async fn list(&self) -> Result<Vec<Project>> {
        let records = self.records().await?;
        let mut projects: Vec<_> = records
            .into_iter()
            .filter(|(_, record)| record.deleted_ms.is_none())
            .map(|(id, record)| Project {
                id,
                name: record.name,
                members: record.members,
            })
            .collect();
        projects.sort_by_key(|project| project.name.to_lowercase());
        Ok(projects)
    }

    /// Deleted projects that can still be restored.
    pub async fn deleted(&self) -> Result<Vec<Deleted>> {
        let records: Vec<(String, Record)> = self.system.list("projects").await?;
        Ok(records
            .into_iter()
            .filter_map(|(id, record)| {
                let until_ms = record.until_ms().filter(|at| *at > now_ms())?;
                Some(Deleted {
                    id,
                    name: record.name,
                    until_ms,
                })
            })
            .collect())
    }

    /// By id only. Reads a single record when there is one.
    pub async fn get(&self, id: &str) -> Result<Option<Project>> {
        match self.system.get::<Record>("projects", id).await? {
            Some(record) if record.deleted_ms.is_some() => Ok(None),
            Some(record) => Ok(Some(Project {
                id: id.into(),
                name: record.name,
                members: record.members,
            })),
            None => Ok(self.list().await?.into_iter().find(|p| p.id == id)),
        }
    }

    /// By id or name.
    pub async fn find(&self, reference: &str) -> Result<Option<Project>> {
        let wanted = reference.trim().to_lowercase();
        let projects = self.list().await?;
        let by_id = projects.iter().find(|p| p.id == reference.trim());
        Ok(by_id
            .or_else(|| projects.iter().find(|p| p.name.to_lowercase() == wanted))
            .cloned())
    }

    /// `None` if the name is taken.
    pub async fn create(&self, name: &str) -> Result<Option<Project>> {
        let name = check_name(name)?;
        if self.find(name).await?.is_some() {
            return Ok(None);
        }
        let existing: BTreeSet<_> = self.records().await?.into_keys().collect();
        let base = slug(name);
        for n in 1.. {
            let id = if n == 1 {
                base.clone()
            } else {
                format!("{base}-{n}")
            };
            let record = Record::new(name);
            if !existing.contains(&id) && self.system.create("projects", &id, &record).await? {
                return Ok(Some(Project {
                    id,
                    name: name.into(),
                    members: None,
                }));
            }
        }
        unreachable!("some number is always free")
    }

    /// False if the name is taken by another project.
    pub async fn rename(&self, id: &str, name: &str) -> Result<bool> {
        let name = check_name(name)?;
        if self.find(name).await?.is_some_and(|other| other.id != id) {
            return Ok(false);
        }
        self.change(id, |record| record.name = name.into()).await?;
        Ok(true)
    }

    /// `None` opens the project to everyone with an account.
    pub async fn set_members(&self, id: &str, members: Option<Vec<String>>) -> Result<()> {
        self.change(id, |record| record.members = members).await
    }

    /// Hides the project. Its data stays until [`Self::purge`].
    pub async fn delete(&self, id: &str) -> Result<()> {
        ensure!(id != self.default, "the default project cannot be deleted");
        self.change(id, |record| record.deleted_ms = Some(now_ms())).await
    }

    /// False if there is nothing to restore or another project took the name.
    pub async fn restore(&self, id: &str) -> Result<bool> {
        let Some(project) = self.deleted().await?.into_iter().find(|p| p.id == id) else {
            return Ok(false);
        };
        if self.find(&project.name).await?.is_some() {
            return Ok(false);
        }
        self.change(id, |record| record.deleted_ms = None).await?;
        Ok(true)
    }

    async fn change(&self, id: &str, edit: impl FnOnce(&mut Record)) -> Result<()> {
        let mut record = self
            .system
            .get("projects", id)
            .await?
            .unwrap_or_else(|| Record::new(id));
        edit(&mut record);
        self.system.put("projects", id, &record).await
    }

    /// Removes the data of projects that were deleted long ago. Returns their ids.
    pub async fn purge(&self) -> Result<Vec<String>> {
        let records: Vec<(String, Record)> = self.system.list("projects").await?;
        let mut purged = vec![];
        for (id, record) in records {
            if record.purged || record.until_ms().is_none_or(|at| at > now_ms()) {
                continue;
            }
            let objects = self.store.list(Some(&Path::from("ws").join(id.as_str())));
            let paths = objects.map_ok(|object| object.location).boxed();
            self.store
                .delete_stream(paths)
                .try_for_each(|_| async { Ok(()) })
                .await
                .with_context(|| format!("cannot remove the data of {id}"))?;
            self.change(&id, |record| record.purged = true).await?;
            purged.push(id);
        }
        Ok(purged)
    }
}

fn check_name(name: &str) -> Result<&str> {
    let name = name.trim();
    ensure!(
        !name.is_empty() && name.chars().count() <= 60 && !name.contains(char::is_control),
        "a project name has 1 to 60 characters"
    );
    Ok(name)
}

/// The name in latin letters and digits, for addresses and the command line.
fn slug(name: &str) -> String {
    const CYRILLIC: &str = "абвгдеёжзийклмнопрстуфхцчшщъыьэюя";
    const LATIN: [&str; 33] = [
        "a", "b", "v", "g", "d", "e", "e", "zh", "z", "i", "y", "k", "l", "m", "n", "o", "p", "r", "s", "t",
        "u", "f", "h", "ts", "ch", "sh", "sch", "", "y", "", "e", "yu", "ya",
    ];
    let mut words = String::new();
    for c in name.to_lowercase().chars() {
        match CYRILLIC.chars().position(|known| known == c) {
            Some(at) => words += LATIN[at],
            None if c.is_ascii_alphanumeric() => words.push(c),
            None => words.push(' '),
        }
    }
    let slug = words.split_whitespace().collect::<Vec<_>>().join("-");
    if slug.is_empty() { "project".into() } else { slug }
}

#[cfg(test)]
mod tests {
    use object_store::{ObjectStoreExt, memory::InMemory};

    use super::*;

    #[tokio::test]
    async fn projects_are_created_found_and_renamed() {
        let store: Arc<dyn ObjectStore> = Arc::new(InMemory::new());
        store.put(&Path::from("ws/old/log/x"), "x".into()).await.unwrap();
        let projects = Projects::new(store, "main");
        assert_eq!(projects.list().await.unwrap().len(), 2);

        let id = async |name: &str| projects.create(name).await.unwrap().map(|p| p.id);
        assert_eq!(id("Mobile app").await.as_deref(), Some("mobile-app"));
        assert_eq!(id("mobile APP").await, None);
        assert_eq!(id("Mobile: app!").await.as_deref(), Some("mobile-app-2"));
        assert_eq!(id("Запуск в Алматы").await.as_deref(), Some("zapusk-v-almaty"));
        assert_eq!(id("日本").await.as_deref(), Some("project"));
        assert_eq!(id("Old").await, None);
        assert!(projects.create("  ").await.is_err());

        assert!(!projects.rename("main", "запуск в алматы").await.unwrap());
        assert!(projects.rename("main", "Работа").await.unwrap());
        assert_eq!(projects.find("работа").await.unwrap().unwrap().id, "main");
        assert_eq!(projects.find("main").await.unwrap().unwrap().name, "Работа");
    }

    #[tokio::test]
    async fn deleted_projects_can_be_restored_until_they_are_purged() {
        let store: Arc<dyn ObjectStore> = Arc::new(InMemory::new());
        let projects = Projects::new(store.clone(), "main");
        let data = Path::from("ws/old/log/x");
        let neighbor = Path::from("ws/old-2/log/x");
        store.put(&data, "x".into()).await.unwrap();
        store.put(&neighbor, "x".into()).await.unwrap();
        let members = Some(vec!["ann".to_owned()]);
        projects.set_members("old", members.clone()).await.unwrap();
        projects.rename("old", "Older").await.unwrap();
        assert_eq!(projects.get("old").await.unwrap().unwrap().members, members);

        assert!(projects.delete("main").await.is_err());
        projects.delete("old").await.unwrap();
        assert!(projects.get("old").await.unwrap().is_none());
        assert!(projects.find("Older").await.unwrap().is_none());
        assert_eq!(projects.deleted().await.unwrap()[0].name, "Older");
        assert!(projects.purge().await.unwrap().is_empty());

        // The id stays taken, and so does the name after someone else uses it.
        assert_eq!(projects.create("old").await.unwrap().unwrap().id, "old-3");
        let other = projects.create("Older").await.unwrap().unwrap().id;
        assert!(!projects.restore("old").await.unwrap());
        projects.rename(&other, "Newer").await.unwrap();
        assert!(projects.restore("old").await.unwrap());
        assert_eq!(projects.get("old").await.unwrap().unwrap().members, members);

        let long_ago = now_ms() - KEEP_DELETED_MS - 1;
        projects
            .change("old", |r| r.deleted_ms = Some(long_ago))
            .await
            .unwrap();
        assert!(!projects.restore("old").await.unwrap());
        assert_eq!(projects.purge().await.unwrap(), ["old"]);
        assert!(store.head(&data).await.is_err());
        assert!(store.head(&neighbor).await.is_ok());
        assert!(projects.purge().await.unwrap().is_empty());
        assert!(projects.get("old").await.unwrap().is_none());
    }
}
