//! Markdown folders in and out.

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result};
use recall_engine::{Engine, NewPage, archive::file_name};

pub async fn import(engine: &Engine, folder: &Path) -> Result<String> {
    let mut files = vec![];
    collect(folder, &mut files)?;
    files.sort();
    let mut titles = HashSet::new();
    let mut pages = vec![];
    for file in files {
        let text =
            std::fs::read_to_string(&file).with_context(|| format!("cannot read {}", file.display()))?;
        // Obsidian links by file name; the folder is added only if names repeat.
        let relative = file.strip_prefix(folder)?.with_extension("");
        let name = relative
            .file_name()
            .context("file without a name")?
            .to_string_lossy()
            .into_owned();
        let title = if titles.insert(name.to_lowercase()) {
            name
        } else {
            relative.to_string_lossy().into_owned()
        };
        titles.insert(title.to_lowercase());
        let folder = relative.parent().unwrap_or(Path::new(""));
        pages.push(NewPage {
            folder: folder.to_string_lossy().replace('\\', "/"),
            title,
            text,
        });
    }
    let total = pages.len();
    let skipped = engine.import(pages).await?;
    let mut answer = format!("Imported {} pages.", total - skipped.len());
    if !skipped.is_empty() {
        answer += &format!(" Skipped, the title is taken: {}", skipped.join(", "));
    }
    Ok(answer)
}

fn collect(folder: &Path, files: &mut Vec<PathBuf>) -> Result<()> {
    for entry in std::fs::read_dir(folder).with_context(|| format!("cannot open {}", folder.display()))? {
        let entry = entry?;
        let path = entry.path();
        // Symbolic links are skipped: they may lead outside or in circles.
        let kind = entry.file_type()?;
        if entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        if kind.is_dir() {
            collect(&path, files)?;
        } else if kind.is_file() && path.extension().is_some_and(|e| e.eq_ignore_ascii_case("md")) {
            files.push(path);
        }
    }
    Ok(())
}

pub async fn export(engine: &Engine, folder: &Path) -> Result<String> {
    std::fs::create_dir(folder).with_context(|| format!("cannot create {}", folder.display()))?;
    let pages = engine.pages().await?;
    let mut names = HashSet::new();
    for page in &pages {
        // Page titles may come from anyone, so they must not form a path.
        let mut name = file_name(&page.title);
        let mut place = folder.to_owned();
        for part in page
            .folder
            .split('/')
            .map(file_name)
            .filter(|part| !part.is_empty())
        {
            place.push(part);
        }
        let path = |name: &str| place.join(name).to_string_lossy().to_lowercase();
        if name.is_empty() || !names.insert(path(&name)) {
            name = format!("{name} {}", page.id);
        }
        std::fs::create_dir_all(&place)?;
        std::fs::write(place.join(format!("{name}.md")), &page.body)?;
    }
    Ok(format!("Exported {} pages to {}", pages.len(), folder.display()))
}
