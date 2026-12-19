//! The little of Markdown that search and links need.

use std::ops::Range;

/// Longer blocks are split at line ends, so that search can point precisely.
const MAX_BLOCK: usize = 1200;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    /// Headings above the block, outermost first, joined with " › ".
    pub path: String,
    /// 1 to 6 for a heading, 0 for anything else.
    pub heading: u8,
    /// The title without `#` for a heading, otherwise the source as is.
    pub text: String,
    /// Where the block is in the source, in bytes.
    pub range: Range<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Link {
    /// Empty for a plain link, `depends on` for `depends on:: [[Page]]`.
    pub relation: String,
    pub target: String,
}

/// Splits Markdown into headings and blocks separated by blank lines.
/// Code fences are never mistaken for headings or split at blank lines.
pub fn blocks(body: &str) -> Vec<Block> {
    let mut result = vec![];
    let mut open: Vec<(u8, &str)> = vec![];
    let mut fence: Option<&str> = None;
    let (mut start, mut at) = (0, 0); // the pending block is body[start..at]

    let flush = |result: &mut Vec<Block>, open: &[(u8, &str)], range: Range<usize>| {
        let text = body[range.clone()].trim_end();
        if !text.trim().is_empty() {
            result.push(Block {
                path: join(open),
                heading: 0,
                text: text.to_owned(),
                range: range.start..range.start + text.len(),
            });
        }
    };

    for line in body.split_inclusive('\n') {
        let marker = ["```", "~~~"]
            .into_iter()
            .find(|m| line.trim_start().starts_with(m));
        let next = at + line.len();
        if fence.is_none() {
            let title = heading(line.trim_end());
            if title.is_some() || line.trim().is_empty() {
                flush(&mut result, &open, start..at);
                start = next;
            }
            if let Some((level, title)) = title {
                open.retain(|(l, _)| *l < level);
                result.push(Block {
                    path: join(&open),
                    heading: level,
                    text: title.to_owned(),
                    range: at..at + line.trim_end().len(),
                });
                open.push((level, title));
            }
            if start == next {
                at = next;
                continue;
            }
        }
        if at > start && next - start > MAX_BLOCK {
            flush(&mut result, &open, start..at);
            start = at;
        }
        at = next;
        match (fence, marker) {
            (None, Some(_)) => fence = marker,
            (Some(current), Some(m)) if m == current => fence = None,
            _ => {}
        }
    }
    flush(&mut result, &open, start..at);
    result
}

fn join(open: &[(u8, &str)]) -> String {
    open.iter()
        .map(|(_, title)| *title)
        .collect::<Vec<_>>()
        .join(" › ")
}

fn heading(line: &str) -> Option<(u8, &str)> {
    let title = line.trim_start_matches('#');
    let level = line.len() - title.len();
    let valid = (1..=6).contains(&level) && title.starts_with(' ') && !title.trim().is_empty();
    valid.then(|| (level as u8, title.trim().trim_end_matches('#').trim_end()))
}

/// `[[Page]]`, `[[Page|label]]` and `relation:: [[Page]]`, outside code fences.
pub fn links(body: &str) -> Vec<Link> {
    let mut result = vec![];
    let mut fenced = false;
    for line in body.lines() {
        let trimmed = line.trim_start().trim_start_matches(['-', '*']).trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            fenced = !fenced;
        }
        if fenced {
            continue;
        }
        let relation = match trimmed.split_once(":: ") {
            Some((name, rest)) if !name.contains("[[") && rest.trim_start().starts_with("[[") => name.trim(),
            _ => "",
        };
        for (link, _) in line.split("[[").skip(1).filter_map(|rest| rest.split_once("]]")) {
            let target = link.split(['|', '#']).next().unwrap_or_default().trim();
            if !target.is_empty() {
                let link = Link {
                    relation: relation.to_owned(),
                    target: target.to_owned(),
                };
                if !result.contains(&link) {
                    result.push(link);
                }
            }
        }
    }
    result
}

/// Points links at a renamed page: `[[old]]`, `[[old|label]]` and `[[old#part]]`.
pub fn rename_links(body: &str, old: &str, new: &str) -> String {
    let old = old.trim().to_lowercase();
    let mut result = String::with_capacity(body.len());
    let mut rest = body;
    while let Some(at) = rest.find("[[") {
        let (before, link) = rest.split_at(at + 2);
        result += before;
        let end = link.find(['|', '#', ']', '\n']).unwrap_or(link.len());
        let target = &link[..end];
        result += if target.trim().to_lowercase() == old {
            new
        } else {
            target
        };
        rest = &link[end..];
    }
    result + rest
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_heading_path_and_code() {
        let body = "intro\n\n# A\ntext\n## B\n```sh\n# not a heading\n\nls\n```\n# C\nend";
        for block in blocks(body) {
            assert!(body[block.range.clone()].ends_with(&block.text));
        }
        let found: Vec<_> = blocks(body)
            .into_iter()
            .map(|b| (b.path, b.heading, b.text))
            .collect();
        let expected = [
            ("", 0, "intro"),
            ("", 1, "A"),
            ("A", 0, "text"),
            ("A", 2, "B"),
            ("A › B", 0, "```sh\n# not a heading\n\nls\n```"),
            ("", 1, "C"),
            ("C", 0, "end"),
        ];
        assert_eq!(found, expected.map(|(p, h, t)| (p.to_owned(), h, t.to_owned())));
    }

    #[test]
    fn splits_long_lists_by_line() {
        let body = "- пункт списка\n".repeat(200);
        let found = blocks(&body);
        assert!(found.len() > 1 && found.iter().all(|b| b.text.len() <= MAX_BLOCK));
        assert_eq!(found.iter().map(|b| b.text.lines().count()).sum::<usize>(), 200);
    }

    #[test]
    fn renames_only_exact_targets() {
        let body = "[[Old]] [[old|x]] [[Old#a]] [[Older]] Old [[new";
        assert_eq!(
            rename_links(body, "Old", "New"),
            "[[New]] [[New|x]] [[New#a]] [[Older]] Old [[new"
        );
    }

    #[test]
    fn finds_links_and_relations() {
        let body =
            "a [[Один]] b [[Two#part|два]] [[]] [[open\n- depends on:: [[X]], [[Y]]\n```\n[[ -f x ]]\n```";
        let found: Vec<_> = links(body).into_iter().map(|l| (l.relation, l.target)).collect();
        let expected = [
            ("", "Один"),
            ("", "Two"),
            ("depends on", "X"),
            ("depends on", "Y"),
        ];
        assert_eq!(found, expected.map(|(r, t)| (r.to_owned(), t.to_owned())));
    }
}
