//! A whole project in one file, to keep a copy or to move it to another server.
//!
//! ```text
//! recall.json       {"format": 1, "name": "...", "folders": ["..."]}
//! pages/{id}.loro   documents with their history, so links and ids stay the same
//! files/{name}      pictures that pages show
//! ```
//!
//! The Markdown one has `.md` files in folders and the pictures in `files/`.

use std::{
    collections::{BTreeSet, HashSet},
    fs::File,
    io::{Read, Seek, Write},
    sync::atomic::Ordering,
};

use anyhow::{Context, Result, bail, ensure};
use bytes::Bytes;
use recall_core::Doc;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::task::JoinSet;
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

use crate::{Engine, check_title, folders};

/// Comes first in the archive: by its name at the start of the file it is told from other archives.
const MANIFEST: &str = "recall.json";
const FORMAT: u32 = 1;
const PARALLEL: usize = 16;

/// What is unpacked is counted: a small archive may unfold into terabytes.
const MAX_TOTAL: u64 = 8 << 30;
const MAX_MANIFEST: u64 = 8 << 20;
const MAX_PAGE: u64 = 64 << 20;
const MAX_FILE: u64 = 20 << 20;
const MAX_ENTRIES: usize = 200_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    Recall,
    Markdown,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Manifest {
    format: u32,
    pub name: String,
    #[serde(default)]
    folders: Vec<String>,
}

type Entry = (String, Vec<u8>);

/// Names of pictures in a text: `/files/{name}`.
pub fn pictures(text: &str) -> BTreeSet<String> {
    let names = text.split("/files/").skip(1).filter_map(|rest| {
        let plain = |c: char| !c.is_ascii_alphanumeric();
        let (stem, rest) = rest.split_at(rest.find(plain)?);
        let rest = rest.strip_prefix('.')?;
        let kind = &rest[..rest.find(plain).unwrap_or(rest.len())];
        (!stem.is_empty() && !kind.is_empty()).then(|| format!("{stem}.{kind}"))
    });
    names.collect()
}

/// Titles come from anyone, so they must not form a path.
pub fn file_name(text: &str) -> String {
    let safe = |c: char| {
        if "/\\:*?\"<>|".contains(c) || c.is_control() {
            '-'
        } else {
            c
        }
    };
    let name: String = text.chars().map(safe).collect();
    name.trim_start_matches('.')
        .chars()
        .take(80)
        .collect::<String>()
        .trim()
        .to_owned()
}

impl Engine {
    /// Writes the archive into `out`. Pages deleted by now are not included.
    pub async fn export(&self, name: &str, format: Format, out: impl Write + Seek) -> Result<()> {
        let mut zip = ZipWriter::new(out);
        let packed = SimpleFileOptions::default();
        let stored = packed.compression_method(zip::CompressionMethod::Stored);
        let folders = self.folders().await?;
        let pages = self.pages().await?;

        let mut wanted = BTreeSet::new();
        for page in &pages {
            wanted.extend(pictures(&page.body));
        }
        if format == Format::Recall {
            let manifest = Manifest {
                format: FORMAT,
                name: name.into(),
                folders,
            };
            zip.start_file(MANIFEST, packed)?;
            zip.write_all(&serde_json::to_vec_pretty(&manifest)?)?;
            let log = std::sync::Arc::new(self.ws.log(0).await?); // must precede the snapshot listing
            let snapshots = std::sync::Arc::new(self.ws.all_snapshots().await?);
            for chunk in pages.chunks(PARALLEL) {
                let mut tasks = JoinSet::new();
                for page in chunk {
                    let (ws, id) = (self.ws.clone(), page.id.clone());
                    let (log, snapshots) = (log.clone(), snapshots.clone());
                    tasks.spawn(async move {
                        let doc = ws.load_listed(&id, &log, Some(&snapshots)).await?.doc;
                        Ok::<_, anyhow::Error>((id, doc.snapshot()?))
                    });
                }
                while let Some(done) = tasks.join_next().await {
                    let (id, snapshot) = done??;
                    zip.start_file(format!("pages/{id}.loro"), packed)?;
                    zip.write_all(&snapshot)?;
                }
            }
        }

        let mut found = HashSet::new();
        let wanted: Vec<_> = wanted.into_iter().collect();
        for chunk in wanted.chunks(PARALLEL) {
            let mut tasks = JoinSet::new();
            for name in chunk {
                let (ws, name) = (self.ws.clone(), name.clone());
                tasks.spawn(async move { (ws.blob(&name).await, name) });
            }
            while let Some(done) = tasks.join_next().await {
                let (data, name) = done?;
                // The text may mention a picture that was never here.
                if let Some(data) = data? {
                    zip.start_file(format!("files/{name}"), stored)?;
                    zip.write_all(&data)?;
                    found.insert(name);
                }
            }
        }

        if format == Format::Markdown {
            let place = |path: &str| {
                let names = path.split('/').map(file_name).filter(|name| !name.is_empty());
                names.map(|name| name + "/").collect::<String>()
            };
            let mut taken = HashSet::new();
            for folder in self.folders().await? {
                let path = place(&folder);
                if !path.is_empty() && taken.insert(path.to_lowercase()) {
                    zip.add_directory(path, packed)?;
                }
            }
            for page in &pages {
                let (folder, mut title) = (place(&page.folder), file_name(&page.title));
                if title.is_empty() || !taken.insert(format!("{folder}{title}.md").to_lowercase()) {
                    title = format!("{title} {}", page.id);
                }
                zip.start_file(format!("{folder}{title}.md"), packed)?;
                let up = "../".repeat(folder.matches('/').count());
                let mut text = page.body.clone();
                for name in pictures(&page.body).intersection(&found.iter().cloned().collect()) {
                    for open in ["(", "(<"] {
                        text = text.replace(
                            &format!("{open}/files/{name}"),
                            &format!("{open}{up}files/{name}"),
                        );
                    }
                }
                zip.write_all(text.as_bytes())?;
            }
        }
        zip.finish()?;
        Ok(())
    }

    /// Fills an empty project with what is in the archive. Check it with [`inspect`] first.
    pub async fn restore(&self, archive: File) -> Result<usize> {
        let mut reader = Reader::open(archive)?;
        let manifest = reader.manifest()?;
        ensure!(self.list().await?.is_empty(), "the project is not empty");
        for folder in manifest.folders {
            self.ws.put_folder(&folders::check(&folder)?).await?;
        }
        let mut pages = 0;
        let mut tasks = JoinSet::new();
        while let Some((name, data)) = reader.next()? {
            let ws = self.ws.clone();
            if tasks.len() >= PARALLEL {
                tasks.join_next().await.expect("there are tasks")??;
            }
            if let Some(name) = name.strip_prefix("files/") {
                let name = name.to_owned();
                tasks.spawn(async move { ws.put_blob(&name, Bytes::from(data)).await });
            } else if let Some(id) = page_id(&name) {
                let (id, snapshot) = (id.to_owned(), read_page(data)?.snapshot()?);
                pages += 1;
                tasks.spawn(async move { ws.append(&id, snapshot).await.map(drop) });
            }
        }
        while let Some(done) = tasks.join_next().await {
            done??;
        }
        self.dirty.store(true, Ordering::Relaxed);
        Ok(pages)
    }
}

/// Reads all of the archive without keeping anything, so that a damaged one leaves no traces.
/// Slow: does not belong on an async thread.
pub fn inspect(archive: File) -> Result<Manifest> {
    let mut reader = Reader::open(archive)?;
    let manifest = reader.manifest()?;
    for folder in &manifest.folders {
        folders::check(folder)?;
    }
    while let Some((name, data)) = reader.next()? {
        if let Some(name) = name.strip_prefix("files/") {
            // A name is the hash of the content, and the server trusts its ending.
            let hash: String = Sha256::digest(&data).iter().map(|b| format!("{b:02x}")).collect();
            let kind = image_type(&data).with_context(|| format!("{name} is not a picture"))?;
            ensure!(name == format!("{hash}.{kind}"), "{name} is damaged");
        } else if let Some(id) = page_id(&name) {
            ensure!(
                !id.is_empty() && id.len() <= 40 && id.bytes().all(|b| b.is_ascii_alphanumeric()),
                "a page has a wrong id"
            );
            read_page(data).with_context(|| format!("page {id}"))?;
        }
    }
    Ok(manifest)
}

fn page_id(name: &str) -> Option<&str> {
    name.strip_prefix("pages/")?.strip_suffix(".loro")
}

fn read_page(data: Vec<u8>) -> Result<Doc> {
    let doc = Doc::from_parts(&[data])?;
    ensure!(!doc.is_incomplete() && !doc.is_deleted(), "not a whole page");
    check_title(&doc.title())?;
    ensure!(folders::check(&doc.folder())? == doc.folder(), "a wrong folder");
    Ok(doc)
}

/// The type is decided by the content: a name or a header can lie, and SVG can carry scripts.
pub fn image_type(data: &[u8]) -> Option<&'static str> {
    match data {
        [0x89, b'P', b'N', b'G', ..] => Some("png"),
        [0xff, 0xd8, 0xff, ..] => Some("jpg"),
        [b'G', b'I', b'F', b'8', ..] => Some("gif"),
        _ if data.starts_with(b"RIFF") && data.get(8..12) == Some(b"WEBP") => Some("webp"),
        _ if matches!(data.get(4..12), Some(b"ftypavif" | b"ftypavis")) => Some("avif"),
        _ => None,
    }
}

struct Reader {
    zip: ZipArchive<File>,
    next: usize,
    left: u64,
}

impl Reader {
    fn open(archive: File) -> Result<Self> {
        let zip = ZipArchive::new(archive).context("not an archive")?;
        ensure!(zip.len() <= MAX_ENTRIES, "too many files");
        Ok(Self {
            zip,
            next: 0,
            left: MAX_TOTAL,
        })
    }

    fn manifest(&mut self) -> Result<Manifest> {
        let file = self.zip.by_name(MANIFEST).context("not a project of Recall")?;
        let mut data = vec![];
        file.take(MAX_MANIFEST).read_to_end(&mut data)?;
        let manifest: Manifest = serde_json::from_slice(&data)?;
        if manifest.format != FORMAT {
            bail!("format {} needs a newer version of Recall", manifest.format);
        }
        Ok(manifest)
    }

    /// The next page or picture.
    fn next(&mut self) -> Result<Option<Entry>> {
        while self.next < self.zip.len() {
            let file = self.zip.by_index(self.next)?;
            self.next += 1;
            let name = file.name()?.into_owned();
            let limit = match name.split_once('/') {
                Some(("pages", _)) => MAX_PAGE,
                Some(("files", _)) => MAX_FILE,
                _ => continue,
            };
            if file.is_dir() {
                continue;
            }
            let mut data = vec![];
            file.take(limit + 1).read_to_end(&mut data)?;
            let size = data.len() as u64;
            ensure!(size <= limit && size <= self.left, "{name} is too large");
            self.left -= size;
            return Ok(Some((name, data)));
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_pictures() {
        let text = "![a](/files/ab1.png) ![b](</files/c.jpg> \"x\") /files/../x.png /files/.png https://x.y/files/d.webp";
        assert_eq!(Vec::from_iter(pictures(text)), ["ab1.png", "c.jpg", "d.webp"]);
    }
}
