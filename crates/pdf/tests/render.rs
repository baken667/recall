use bytes::Bytes;
use recall_pdf::{Page, render};

const PICTURE: &[u8] = include_bytes!("picture.png");

fn pdf(text: &str) -> Vec<u8> {
    let page = Page {
        title: "Проверка \"кавычек\" \\ #eval",
        text,
        picture: &|address| match address {
            "/files/dot.png" => Some(Bytes::from_static(PICTURE)),
            "/files/cut.png" => Some(Bytes::from_static(&PICTURE[..60])),
            _ => None,
        },
        address: &|title| (title == "Postgres").then(|| "https://example.com/p/1".into()),
    };
    render(&page).unwrap()
}

fn has(pdf: &[u8], text: &str) -> bool {
    pdf.windows(text.len()).any(|part| part == text.as_bytes())
}

#[test]
fn everything_the_editor_knows_is_drawn() {
    let text = include_str!("page.md");
    let made = pdf(text);
    assert!(made.starts_with(b"%PDF-"));
    assert!(has(&made, "https://example.com/p/1") && has(&made, "https://bare.example.com/a?b=c"));
    assert!(!has(&made, "javascript:"));
    assert!(has(&made, "/Subtype/Image"));
    if let Ok(path) = std::env::var("SAVE_PDF") {
        std::fs::write(path, made).unwrap();
    }
}

#[test]
fn strange_pages_do_not_fail() {
    for text in [
        "",
        "#read(\"/etc/passwd\") $x$ `#panic()` \"}) #panic(",
        "|a|\n|-|\n||\n",
        "- [x]\n- \n  - [ ] a\n\n1. \n",
        "[empty]() [[ ]] https:// http://",
        "99999999999. x",
        "\u{0}\u{7}\u{202e}",
    ] {
        assert!(pdf(text).starts_with(b"%PDF-"), "{text:?}");
    }
    pdf(&">".repeat(50_000));
    pdf(&"- ".repeat(5_000));
    pdf(&format!("{}x{}", "**_".repeat(3000), "_**".repeat(3000)));
}

#[test]
fn a_damaged_picture_does_not_take_the_others_away() {
    let made = pdf("![cut](/files/cut.png) ![dot](/files/dot.png)");
    assert!(has(&made, "/Subtype/Image"));
}
