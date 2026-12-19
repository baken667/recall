//! A page as a PDF. Markdown is turned into a Typst document, where everything people wrote
//! is inside string literals, so a page can never run code.

mod markdown;

use std::sync::LazyLock;

use anyhow::{Result, anyhow};
use bytes::Bytes;
use typst::{
    Library, LibraryExt, World,
    diag::{FileError, FileResult, SourceDiagnostic},
    ecow::EcoVec,
    foundations::{Bytes as TypstBytes, Datetime, Duration, Smart},
    syntax::{FileId, Source},
    text::{Font, FontBook},
    utils::LazyHash,
};
use typst_kit::fonts::{self, FontStore};
use typst_layout::PagedDocument;
use typst_pdf::PdfOptions;

pub struct Page<'a> {
    pub title: &'a str,
    pub text: &'a str,
    /// The file of a picture by its address in the text, such as `/files/ab12.png`.
    pub picture: &'a dyn Fn(&str) -> Option<Bytes>,
    /// Where `[[a page]]` is on the web.
    pub address: &'a dyn Fn(&str) -> Option<String>,
}

static LIBRARY: LazyLock<LazyHash<Library>> = LazyLock::new(|| LazyHash::new(Library::default()));

/// Our own fonts are always the same. Fonts of the system help only with characters they lack,
/// such as emoji and Chinese.
static FONTS: LazyLock<FontStore> = LazyLock::new(|| {
    let own: [&[u8]; 6] = [
        include_bytes!("../fonts/Inter_400Regular.ttf"),
        include_bytes!("../fonts/Inter_400Regular_Italic.ttf"),
        include_bytes!("../fonts/Inter_600SemiBold.ttf"),
        include_bytes!("../fonts/Inter_600SemiBold_Italic.ttf"),
        include_bytes!("../fonts/JetBrainsMono_400Regular.ttf"),
        include_bytes!("../fonts/JetBrainsMono_700Bold.ttf"),
    ];
    let mut store = FontStore::new();
    for data in own {
        for font in Font::iter(TypstBytes::new(data)) {
            let info = font.info().clone();
            store.push((font, info));
        }
    }
    store.extend(fonts::system());
    store
});

struct Document {
    main: Source,
    pictures: Vec<Bytes>,
}

impl World for Document {
    fn library(&self) -> &LazyHash<Library> {
        &LIBRARY
    }
    fn book(&self) -> &LazyHash<FontBook> {
        FONTS.book()
    }
    fn main(&self) -> FileId {
        self.main.id()
    }
    fn source(&self, id: FileId) -> FileResult<Source> {
        if id == self.main.id() {
            Ok(self.main.clone())
        } else {
            Err(FileError::AccessDenied)
        }
    }
    /// Only pictures of this page; the disk and the network are out of reach.
    fn file(&self, id: FileId) -> FileResult<TypstBytes> {
        let name = id.vpath().file_name().and_then(|name| name.parse::<usize>().ok());
        let found = name.and_then(|n| self.pictures.get(n));
        found
            .map(|data| TypstBytes::new(data.clone()))
            .ok_or(FileError::AccessDenied)
    }
    fn font(&self, index: usize) -> Option<Font> {
        FONTS.font(index)
    }
    fn today(&self, _: Option<Duration>) -> Option<Datetime> {
        None
    }
}

/// Takes a noticeable part of a second and a whole processor, so it does not belong on an async thread.
pub fn render(page: &Page) -> Result<Vec<u8>> {
    let written = markdown::write(page);
    let first = compile(page.title, &written.code, written.pictures);
    // A damaged picture is noticed only when it is drawn. The rest of the page matters more.
    let result = first.or_else(|_| {
        let whole = |address: &str| (page.picture)(address).filter(draws);
        let rest = markdown::write(&Page {
            picture: &whole,
            ..*page
        });
        compile(page.title, &rest.code, rest.pictures)
    });
    // Typst remembers what it did to repeat it faster; a server would only grow from that.
    typst::comemo::evict(0);
    result
}

fn draws(picture: &Bytes) -> bool {
    let only = Page {
        title: "",
        text: "![](picture)",
        picture: &|_| Some(picture.clone()),
        address: &|_| None,
    };
    let written = markdown::write(&only);
    compile("", &written.code, written.pictures).is_ok()
}

fn compile(title: &str, body: &str, pictures: Vec<Bytes>) -> Result<Vec<u8>> {
    let title = markdown::literal(title);
    let main = format!(
        "{}\n#set document(title: {title})\n#name({title})\n#{{\n{body}}}\n",
        include_str!("style.typ")
    );
    let world = Document {
        main: Source::detached(main),
        pictures,
    };
    let document = typst::compile::<PagedDocument>(&world).output.map_err(explain)?;
    let options = PdfOptions {
        creator: Smart::Custom(Some("Recall".into())),
        ..PdfOptions::default()
    };
    typst_pdf::pdf(&document, &options).map_err(explain)
}

fn explain(errors: EcoVec<SourceDiagnostic>) -> anyhow::Error {
    let messages: Vec<_> = errors.iter().map(|e| e.message.as_str()).collect();
    anyhow!("the PDF was not made: {}", messages.join("; "))
}
