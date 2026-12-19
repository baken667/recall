//! Folders only show people where things are: links and search do not depend on them.
//! A path is names joined with `/`; the top level is an empty path.

use std::collections::BTreeSet;

use anyhow::{Result, bail, ensure};
use recall_storage::journal::Action;

use crate::{Engine, resolve};

const MAX_DEPTH: usize = 10;
const MAX_NAME: usize = 100;

/// Tidies a path up. Names go to people and to file names on export.
pub fn check(path: &str) -> Result<String> {
    let names: Vec<_> = path.split('/').map(str::trim).filter(|n| !n.is_empty()).collect();
    ensure!(
        names.len() <= MAX_DEPTH,
        "folders go at most {MAX_DEPTH} levels deep"
    );
    for name in &names {
        ensure!(
            name.chars().count() <= MAX_NAME && !name.contains(char::is_control),
            "a folder name has 1 to {MAX_NAME} characters"
        );
        ensure!(!matches!(*name, "." | ".."), "{name} cannot be a folder name");
    }
    Ok(names.join("/"))
}

pub fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(parent, _)| parent)
}

/// Where `path` goes when `from` becomes `to`; `None` if it is not inside `from`.
fn moved(path: &str, from: &str, to: &str) -> Option<String> {
    let rest = path.strip_prefix(from)?;
    if rest.is_empty() {
        Some(to.to_owned())
    } else if !rest.starts_with('/') {
        None
    } else if to.is_empty() {
        Some(rest[1..].to_owned())
    } else {
        Some(format!("{to}{rest}"))
    }
}

impl Engine {
    /// All folders with the ones above them, by path.
    pub async fn folders(&self) -> Result<Vec<String>> {
        let mut paths = self.ws.folders().await?;
        paths.extend(self.list().await?.into_iter().map(|page| page.folder));
        let mut all = BTreeSet::new();
        for path in paths {
            let mut path = path.as_str();
            while !path.is_empty() && all.insert(path.to_owned()) {
                path = parent(path);
            }
        }
        Ok(all.into_iter().collect())
    }

    /// Returns the tidied path. It is fine if the folder exists.
    pub async fn create_folder(&self, path: &str) -> Result<String> {
        let path = check(path)?;
        ensure!(!path.is_empty(), "a folder needs a name");
        self.ws.put_folder(&path).await?;
        Ok(path)
    }

    /// Puts a page into a folder, which may be new. Returns the path.
    pub async fn move_page(&self, reference: &str, folder: &str) -> Result<String> {
        let folder = check(folder)?;
        let mut index = self.index.lock().await;
        self.refresh(&mut index).await?;
        let page = resolve(&index, reference)?.0;
        if page.folder == folder {
            return Ok(folder);
        }
        // A folder does not disappear together with its last page.
        for path in [&page.folder, &folder] {
            if !path.is_empty() {
                self.ws.put_folder(path).await?;
            }
        }
        self.change(&page.id, |doc| doc.set_folder(&folder)).await?;
        self.record(Action::PageMoved, Some(&page.id), &page.title).await;
        Ok(folder)
    }

    /// Renames a folder or puts it into another one. False if the new place is taken.
    pub async fn move_folder(&self, from: &str, to: &str) -> Result<bool> {
        let (from, to) = (check(from)?, check(to)?);
        ensure!(!from.is_empty() && !to.is_empty(), "a folder needs a name");
        if from == to {
            return Ok(true);
        }
        let folders = self.folders().await?;
        if !folders.contains(&from) {
            bail!("no such folder");
        }
        ensure!(
            moved(&to, &from, "").is_none(),
            "a folder cannot be put into itself"
        );
        if folders.contains(&to) {
            return Ok(false);
        }
        self.relocate(&folders, &from, &to).await?;
        Ok(true)
    }

    /// Everything inside moves one level up.
    pub async fn delete_folder(&self, path: &str) -> Result<()> {
        let path = check(path)?;
        ensure!(!path.is_empty(), "a folder needs a name");
        let folders = self.folders().await?;
        self.relocate(&folders, &path, parent(&path)).await
    }

    /// New places are made first, so a failure in the middle loses nothing and can be repeated.
    async fn relocate(&self, folders: &[String], from: &str, to: &str) -> Result<()> {
        let mut index = self.index.lock().await;
        self.refresh(&mut index).await?;
        let moves: Vec<_> = folders
            .iter()
            .filter_map(|old| Some((old, moved(old, from, to)?)))
            .collect();
        for (_, new) in moves.iter().filter(|(_, new)| !new.is_empty()) {
            check(new)?;
            self.ws.put_folder(new).await?;
        }
        for page in index.pages()? {
            if let Some(new) = moved(&page.folder, from, to) {
                self.change(&page.id, |doc| doc.set_folder(&new)).await?;
            }
        }
        // `a/a` becomes `a` when the outer one is deleted.
        let stays = |old: &str| moves.iter().any(|(_, new)| new == old);
        for (old, _) in moves.iter().filter(|(old, _)| !stays(old)) {
            self.ws.remove_folder(old).await?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_are_tidied_and_moved() {
        assert_eq!(check(" Work / Plans/ ").unwrap(), "Work/Plans");
        assert!(check("a/../b").is_err());
        assert!(check(&["x"; 11].join("/")).is_err());
        assert_eq!(moved("Work/Plans", "Work", "Job").unwrap(), "Job/Plans");
        assert_eq!(moved("Work/Plans", "Work", "").unwrap(), "Plans");
        assert_eq!(moved("Workshop", "Work", "Job"), None);
    }
}
