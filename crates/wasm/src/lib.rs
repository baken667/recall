//! The document for the browser: holds the CRDT, merges and reports what to save.

use recall_core::{Doc, blocks};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub struct Page {
    doc: Doc,
    /// The server has everything up to here.
    saved: Vec<u8>,
    /// What the running save will have brought it to.
    sending: Option<Vec<u8>>,
}

fn error(e: impl std::fmt::Display) -> JsError {
    JsError::new(&e.to_string())
}

#[wasm_bindgen]
impl Page {
    #[wasm_bindgen(constructor)]
    pub fn new(snapshot: &[u8]) -> Result<Page, JsError> {
        let doc = Doc::from_parts(&[snapshot.to_vec()]).map_err(error)?;
        let saved = doc.encoded_version();
        Ok(Self {
            doc,
            saved,
            sending: None,
        })
    }

    pub fn body(&self) -> String {
        self.doc.body()
    }

    pub fn set_body(&self, text: &str) -> Result<(), JsError> {
        if self.doc.body() != text {
            self.doc.set_body(text).map_err(error)?;
        }
        Ok(())
    }

    pub fn is_dirty(&self) -> bool {
        self.doc.encoded_version() != self.saved
    }

    /// The update to send; call `confirm` once the server has it.
    pub fn take(&mut self) -> Result<Option<Vec<u8>>, JsError> {
        if !self.is_dirty() {
            return Ok(None);
        }
        self.sending = Some(self.doc.encoded_version());
        self.doc
            .updates_since_encoded(&self.saved)
            .map(Some)
            .map_err(error)
    }

    pub fn confirm(&mut self) {
        if let Some(version) = self.sending.take() {
            self.saved = version;
        }
    }

    /// Merges the server's document. Must not run while a save is in flight.
    pub fn merge(&mut self, snapshot: &[u8]) -> Result<(), JsError> {
        let theirs = Doc::from_parts(&[snapshot.to_vec()]).map_err(error)?;
        self.doc.import(snapshot).map_err(error)?;
        self.saved = theirs.encoded_version();
        Ok(())
    }
}

/// Names of tags on the page, without `#`.
#[wasm_bindgen]
pub fn tags(text: &str) -> Vec<String> {
    recall_core::tags(text)
}

/// Where each block starts, in UTF-16 units. The first is `#1` in references for AI.
#[wasm_bindgen]
pub fn block_starts(text: &str) -> Vec<u32> {
    let (mut byte, mut unit) = (0, 0);
    blocks(text)
        .iter()
        .map(|block| {
            unit += text[byte..block.range.start].encode_utf16().count() as u32;
            byte = block.range.start;
            unit
        })
        .collect()
}
