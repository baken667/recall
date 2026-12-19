//! Document model. Must stay free of I/O so it also builds for wasm32.

mod markdown;
mod tags;

use anyhow::{Result, anyhow, bail};
use loro::{ExportMode, LoroDoc, VersionVector};
pub use markdown::{Block, Link, blocks, links, rename_links};
pub use tags::{check_tag, rename_tag, tags};

pub struct Doc {
    inner: LoroDoc,
    incomplete: bool,
}

impl Doc {
    pub fn new(title: &str, body: &str) -> Result<Self> {
        let inner = LoroDoc::new();
        inner.get_text("title").insert(0, title)?;
        inner.get_text("body").insert(0, body)?;
        inner.commit();
        Ok(Self {
            inner,
            incomplete: false,
        })
    }

    /// Merges snapshots and updates in any order; duplicates are harmless.
    pub fn from_parts(parts: &[Vec<u8>]) -> Result<Self> {
        if parts.is_empty() {
            return Err(anyhow!("document has no data"));
        }
        let inner = LoroDoc::new();
        let status = inner.import_batch(parts)?;
        Ok(Self {
            inner,
            incomplete: status.pending.is_some(),
        })
    }

    /// True if some update depends on another one that has not arrived yet.
    /// A snapshot exported in this state would silently drop that update.
    pub fn is_incomplete(&self) -> bool {
        self.incomplete
    }

    pub fn title(&self) -> String {
        self.inner.get_text("title").to_string()
    }

    pub fn body(&self) -> String {
        self.inner.get_text("body").to_string()
    }

    pub fn append(&self, text: &str) -> Result<()> {
        let body = self.inner.get_text("body");
        body.insert(body.len_unicode(), text)?;
        self.inner.commit();
        Ok(())
    }

    /// Replaces text that must occur exactly once, so an edit never lands in the wrong place.
    pub fn replace(&self, old: &str, new: &str) -> Result<()> {
        let body = self.body();
        let mut found = body.match_indices(old);
        let (Some((at, _)), false) = (found.next(), old.is_empty()) else {
            bail!("text to replace was not found")
        };
        // Not `found.next()`: it would miss an overlapping occurrence.
        if body[at + old.chars().next().map_or(1, char::len_utf8)..].contains(old) {
            bail!("text to replace occurs more than once, include more context");
        }
        let start = body[..at].chars().count();
        let text = self.inner.get_text("body");
        text.delete(start, old.chars().count())?;
        text.insert(start, new)?;
        self.inner.commit();
        Ok(())
    }

    /// Merges an update from somewhere else.
    pub fn import(&mut self, update: &[u8]) -> Result<()> {
        self.incomplete |= self.inner.import(update)?.pending.is_some();
        Ok(())
    }

    /// Turns the body into `text` with the smallest change, so concurrent edits elsewhere survive.
    pub fn set_body(&self, text: &str) -> Result<()> {
        self.inner.get_text("body").update(text, Default::default())?;
        self.inner.commit();
        Ok(())
    }

    pub fn set_title(&self, title: &str) -> Result<()> {
        let text = self.inner.get_text("title");
        text.delete(0, text.len_unicode())?;
        text.insert(0, title)?;
        self.inner.commit();
        Ok(())
    }

    /// Names from the top folder down, such as `Work/Plans`; empty for the top level.
    pub fn folder(&self) -> String {
        let value = self.inner.get_map("meta").get("folder");
        let text = value.and_then(|v| v.into_value().ok()?.into_string().ok());
        text.map(|text| text.to_string()).unwrap_or_default()
    }

    pub fn set_folder(&self, path: &str) -> Result<()> {
        self.inner.get_map("meta").insert("folder", path)?;
        self.inner.commit();
        Ok(())
    }

    /// Hides the document. History stays, so a concurrent edit cannot fail.
    pub fn delete(&self) -> Result<()> {
        self.inner.get_map("meta").insert("deleted", true)?;
        self.inner.commit();
        Ok(())
    }

    pub fn is_deleted(&self) -> bool {
        self.inner.get_map("meta").get("deleted").is_some()
    }

    pub fn version(&self) -> VersionVector {
        self.inner.oplog_vv()
    }

    pub fn updates_since(&self, from: &VersionVector) -> Result<Vec<u8>> {
        Ok(self.inner.export(ExportMode::updates(from))?)
    }

    /// [`Self::version`] as bytes, for places that cannot hold the type.
    pub fn encoded_version(&self) -> Vec<u8> {
        self.version().encode()
    }

    pub fn updates_since_encoded(&self, from: &[u8]) -> Result<Vec<u8>> {
        self.updates_since(&VersionVector::decode(from)?)
    }

    pub fn snapshot(&self) -> Result<Vec<u8>> {
        Ok(self.inner.export(ExportMode::Snapshot)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_missing_dependency() {
        let doc = Doc::new("t", "a").unwrap();
        let base = doc.snapshot().unwrap();
        doc.append("b").unwrap();
        let v = doc.version();
        doc.append("c").unwrap();
        let last = doc.updates_since(&v).unwrap();
        assert!(Doc::from_parts(&[base, last]).unwrap().is_incomplete());
    }

    #[test]
    fn replaces_only_an_unambiguous_match() {
        let doc = Doc::new("t", "кот и пёс, кот").unwrap();
        assert!(doc.replace("кот", "x").is_err());
        assert!(doc.replace("слон", "x").is_err());
        doc.replace("пёс", "ёж 🦔").unwrap();
        assert_eq!(doc.body(), "кот и ёж 🦔, кот");
        assert!(Doc::new("t", "aaa").unwrap().replace("aa", "b").is_err());
    }
}
