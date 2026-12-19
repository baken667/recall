//! Markdown to Typst code. Looks at the page like the editor does: a new line is a line break,
//! HTML is shown as it is, `[[Page]]` is a link.

use std::{fmt::Write, iter::Peekable};

use bytes::Bytes;
use pulldown_cmark::{Alignment, CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag};

use crate::Page;

/// Deeper pages are shown as their source: nobody writes them on purpose, and they would
/// overflow the stack.
const MAX_DEPTH: usize = 40;
/// Points per pixel: the proportion of a picture to the text is the same as on the screen.
const SCALE: f64 = 0.656;
const WIDTH: f64 = 470.0;
const HEIGHT: f64 = 620.0;
const WIDTH_IN_TABLE: f64 = 140.0;
/// A small file can unfold into gigabytes of pixels.
const MAX_PIXELS: usize = 60_000_000;
/// The limit of Typst.
const MAX_URL: usize = 8000;

pub struct Written {
    pub code: String,
    pub pictures: Vec<Bytes>,
}

pub fn literal(text: &str) -> String {
    let mut result = String::with_capacity(text.len() + 2);
    result.push('"');
    for c in text.chars() {
        match c {
            '"' => result += "\\\"",
            '\\' => result += "\\\\",
            '\n' => result += "\\n",
            '\t' => result += "\\t",
            c if c.is_control() => {}
            c => result.push(c),
        }
    }
    result.push('"');
    result
}

pub fn write(page: &Page) -> Written {
    let options = Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_WIKILINKS
        | Options::ENABLE_YAML_STYLE_METADATA_BLOCKS;
    let (mut depth, mut deepest) = (0usize, 0);
    for event in Parser::new_ext(page.text, options) {
        match event {
            Event::Start(_) => depth += 1,
            Event::End(_) => depth = depth.saturating_sub(1),
            _ => {}
        }
        deepest = deepest.max(depth);
    }
    let mut writer = Writer {
        page,
        events: Parser::new_ext(page.text, options).peekable(),
        pictures: vec![],
        tables: 0,
        lists: 0,
        links: 0,
        mark: None,
    };
    let code = if deepest > MAX_DEPTH {
        format!("raw(block: true, {})\n", literal(page.text))
    } else {
        writer.flow()
    };
    Written {
        code,
        pictures: writer.pictures,
    }
}

struct Writer<'a, I: Iterator<Item = Event<'a>>> {
    page: &'a Page<'a>,
    events: Peekable<I>,
    pictures: Vec<Bytes>,
    tables: usize,
    lists: usize,
    links: usize,
    /// The box of the list item that is being written.
    mark: Option<bool>,
}

impl<'a, I: Iterator<Item = Event<'a>>> Writer<'a, I> {
    /// Everything up to the end of the element that is open now, as lines of code.
    fn flow(&mut self) -> String {
        let mut code = String::new();
        while let Some(event) = self.events.next() {
            match event {
                Event::End(_) => break,
                Event::Start(tag) => code += &self.element(tag),
                Event::Text(text) => code += &self.text(&text),
                Event::Code(text) => line(&mut code, format_args!("raw({})", literal(&text))),
                Event::InlineHtml(html) | Event::Html(html) => line(&mut code, literal(&html)),
                Event::SoftBreak | Event::HardBreak => code += "linebreak()\n",
                Event::Rule => code += "rule\n",
                Event::TaskListMarker(done) => self.mark = self.mark.or(Some(done)),
                Event::FootnoteReference(_) | Event::InlineMath(_) | Event::DisplayMath(_) => {}
            }
        }
        code
    }

    /// The same as one value. The empty content makes it content even if it is only text.
    fn content(&mut self) -> String {
        format!("{{\n[]\n{}}}", self.flow())
    }

    fn element(&mut self, tag: Tag<'a>) -> String {
        let simple = |name: &str, body: String| format!("{name}({body})\n");
        match tag {
            Tag::Paragraph => simple("par", self.content()),
            Tag::Heading { level, .. } => {
                let level = level as usize - HeadingLevel::H1 as usize + 1;
                format!("heading(level: {level}, {})\n", self.content())
            }
            Tag::BlockQuote(_) => simple("quoted", self.content()),
            Tag::Strong => simple("strong", self.content()),
            Tag::Emphasis => simple("emph", self.content()),
            Tag::Strikethrough => simple("strike", self.content()),
            Tag::CodeBlock(kind) => {
                let lang = match kind {
                    CodeBlockKind::Fenced(info) => {
                        info.split_whitespace().next().unwrap_or_default().to_owned()
                    }
                    CodeBlockKind::Indented => String::new(),
                };
                let lang = if lang.is_empty() {
                    String::new()
                } else {
                    format!("lang: {}, ", literal(&lang))
                };
                let source = self.source();
                format!(
                    "raw(block: true, {lang}{})\n",
                    literal(source.trim_end_matches('\n'))
                )
            }
            Tag::HtmlBlock => {
                let source = self.source();
                let source = source.trim();
                if source.starts_with("<!--") && source.ends_with("-->") {
                    return String::new();
                }
                format!("raw(block: true, lang: \"html\", {})\n", literal(source))
            }
            Tag::MetadataBlock(_) => {
                self.source();
                String::new()
            }
            Tag::List(start) => self.list(start),
            Tag::Table(columns) => self.table(&columns),
            Tag::Link {
                dest_url, link_type, ..
            } => {
                let page = matches!(link_type, pulldown_cmark::LinkType::WikiLink { .. });
                let url = if page {
                    let title = dest_url.split(['|', '#']).next().unwrap_or_default().trim();
                    (self.page.address)(title)
                } else {
                    is_web(&dest_url).then(|| dest_url.to_string())
                };
                self.links += 1;
                let body = self.content();
                self.links -= 1;
                match url.filter(|url| url.len() <= MAX_URL) {
                    Some(url) => format!("link({}, {body})\n", literal(&url)),
                    None => format!("{body}\n"),
                }
            }
            Tag::Image { dest_url, title, .. } => {
                let alt = self.source();
                self.picture(&dest_url, &alt, &title)
            }
            // Not enabled, or handled by the element around them.
            _ => self.flow(),
        }
    }

    /// The text inside, without any form.
    fn source(&mut self) -> String {
        let mut text = String::new();
        let mut depth = 0;
        for event in self.events.by_ref() {
            match event {
                Event::Start(_) => depth += 1,
                Event::End(_) if depth == 0 => break,
                Event::End(_) => depth -= 1,
                Event::Text(part) | Event::Code(part) | Event::Html(part) | Event::InlineHtml(part) => {
                    text += &part
                }
                Event::SoftBreak | Event::HardBreak => text.push(' '),
                _ => {}
            }
        }
        text
    }

    /// Bare addresses become links, like in the editor.
    fn text(&self, text: &str) -> String {
        let mut code = String::new();
        let mut rest = text;
        while self.links == 0
            && let Some(at) = ["https://", "http://"].iter().filter_map(|p| rest.find(p)).min()
        {
            let (before, url) = rest.split_at(at);
            let end = url
                .find(|c: char| c.is_whitespace() || "<>\"".contains(c))
                .unwrap_or(url.len());
            let url = url[..end].trim_end_matches(['.', ',', ';', ':', '!', '?', ')', '\'']);
            if !before.is_empty() {
                line(&mut code, literal(before));
            }
            if url.len() > MAX_URL || url.ends_with("//") {
                line(&mut code, literal(url));
            } else {
                line(&mut code, format_args!("link({0}, {0})", literal(url)));
            }
            rest = &rest[at + url.len().max(1)..];
        }
        if !rest.is_empty() {
            line(&mut code, literal(rest));
        }
        code
    }

    fn list(&mut self, start: Option<u64>) -> String {
        let outer = self.mark.take();
        let mut items = vec![];
        // Paragraphs inside items mean there are blank lines between them.
        let mut tight = true;
        self.lists += 1;
        while let Some(Event::Start(Tag::Item)) = self.events.next() {
            let loose = matches!(self.events.peek(), Some(Event::Start(Tag::Paragraph)));
            tight &= !loose;
            self.mark = None;
            let body = self.content();
            let mark = self.mark.take();
            items.push((mark, body));
        }
        self.lists -= 1;
        self.mark = outer;
        let mut code = String::new();
        if items.iter().any(|(mark, _)| mark.is_some()) {
            code += "tasks(\n";
            for (mark, body) in items {
                let mark = mark.map_or("none".into(), |done| done.to_string());
                let _ = writeln!(code, "({mark}, {body}),");
            }
        } else {
            let _ = match start {
                // The limit only guards against a number that Typst cannot read.
                Some(start) => writeln!(code, "enum(start: {}, tight: {tight},", start.min(1 << 31)),
                None => writeln!(code, "list(tight: {tight},"),
            };
            for (_, body) in items {
                let _ = writeln!(code, "{body},");
            }
        }
        code + ")\n"
    }

    fn table(&mut self, columns: &[Alignment]) -> String {
        self.tables += 1;
        let mut rows = vec![];
        // The header and then the rows; the end of the table stops the loop.
        while let Some(Event::Start(Tag::TableHead | Tag::TableRow)) = self.events.next() {
            let mut row = vec![];
            while let Some(Event::Start(Tag::TableCell)) = self.events.next() {
                row.push(self.content());
            }
            rows.push(row);
        }
        self.tables -= 1;
        let aligns: String = columns
            .iter()
            .map(|one| match one {
                Alignment::Center => "center,",
                Alignment::Right => "right,",
                Alignment::Left | Alignment::None => "left,",
            })
            .collect();
        let mut rows = rows.into_iter();
        let header = rows.next().unwrap_or_default().join(",\n");
        let mut code = format!("sheet({}, ({aligns}), ({header},)", columns.len());
        for cell in rows.flatten() {
            code += ",\n";
            code += &cell;
        }
        code + ")\n"
    }

    fn picture(&mut self, address: &str, alt: &str, caption: &str) -> String {
        // The size is written like `alt|300`.
        let (alt, wanted) = match alt.rsplit_once('|') {
            Some((alt, size)) => match size.split('x').next().unwrap_or_default().parse::<f64>() {
                Ok(size) => (alt, Some(size)),
                Err(_) => (alt, None),
            },
            None => (alt, None),
        };
        let file = (self.page.picture)(address).and_then(|data| Some((format(&data)?, data)));
        let Some((format, data)) = file else {
            let words = [caption, alt, address]
                .into_iter()
                .find(|text| !text.trim().is_empty());
            let words = literal(words.unwrap_or_default());
            return if is_web(address) && address.len() <= MAX_URL && self.links == 0 {
                format!("link({}, {words})\n", literal(address))
            } else {
                format!("text(fill: faded, {words})\n")
            };
        };
        let (width, height) = imagesize::blob_size(&data)
            .map(|size| (size.width.max(1) as f64, size.height.max(1) as f64))
            .expect("checked by `format`");
        let room = if self.tables > 0 {
            WIDTH_IN_TABLE
        } else {
            WIDTH - 16.0 * self.lists as f64
        };
        let width = (wanted.unwrap_or(width).clamp(8.0, 10_000.0) * SCALE)
            .min(room.max(60.0))
            .min(HEIGHT * width / height)
            .max(4.0);
        let name = self.pictures.len();
        self.pictures.push(data);
        let caption = if caption.trim().is_empty() {
            "none".into()
        } else {
            literal(caption)
        };
        format!(
            "picture({width:.1}pt, image(\"{name}\", format: \"{format}\", width: 100%, alt: {}), {caption})\n",
            literal(alt)
        )
    }
}

fn line(code: &mut String, value: impl std::fmt::Display) {
    let _ = writeln!(code, "{value}");
}

fn is_web(url: &str) -> bool {
    ["https://", "http://", "mailto:"].iter().any(|scheme| {
        url.get(..scheme.len())
            .is_some_and(|start| start.eq_ignore_ascii_case(scheme))
    })
}

/// What Typst can draw. It has no AVIF.
fn format(data: &[u8]) -> Option<&'static str> {
    let size = imagesize::blob_size(data).ok()?;
    if size.width.saturating_mul(size.height) > MAX_PIXELS {
        return None;
    }
    match imagesize::image_type(data).ok()? {
        imagesize::ImageType::Png => Some("png"),
        imagesize::ImageType::Jpeg => Some("jpg"),
        imagesize::ImageType::Gif => Some("gif"),
        imagesize::ImageType::Webp => Some("webp"),
        _ => None,
    }
}
