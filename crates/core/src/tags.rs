//! `#tag` in the text and `tags:` in the front matter, like in Obsidian.

use std::ops::Range;

const MAX_TAG: usize = 100;

const fn marker(c: char) -> bool {
    matches!(c, '_' | '-' | '/')
}

/// The beginning of `text` that can be a name: letters, digits, `_`, `-` and `/`.
fn name(text: &str) -> &str {
    let end = text
        .find(|c: char| !c.is_alphanumeric() && !marker(c))
        .unwrap_or(text.len());
    let name = text[..end].trim_end_matches(['/', '-']);
    // `#1` is a number of something.
    let word = name.chars().any(|c| c.is_alphabetic());
    let whole = name.split('/').all(|part| !part.is_empty());
    if word && whole && name.len() <= MAX_TAG {
        name
    } else {
        ""
    }
}

/// The name without `#`, if the whole text is one tag.
pub fn check_tag(text: &str) -> Option<&str> {
    let text = text.trim();
    let text = text.strip_prefix('#').unwrap_or(text);
    (!text.is_empty() && name(text) == text).then_some(text)
}

/// Every tag once, as it was written first.
pub fn tags(body: &str) -> Vec<String> {
    let mut result: Vec<String> = vec![];
    for range in places(body) {
        let tag = &body[range];
        if result
            .iter()
            .all(|known| known.to_lowercase() != tag.to_lowercase())
        {
            result.push(tag.to_owned());
        }
    }
    result
}

/// Renames the tag and the ones inside it: `work/plans` follows `work`.
pub fn rename_tag(body: &str, old: &str, new: &str) -> String {
    let old = old.to_lowercase();
    let depth = old.split('/').count();
    let (mut result, mut at) = (String::with_capacity(body.len()), 0);
    for range in places(body) {
        let tag = &body[range.clone()];
        let end = tag
            .match_indices('/')
            .nth(depth - 1)
            .map_or(tag.len(), |(at, _)| at);
        if tag[..end].to_lowercase() == old {
            result += &body[at..range.start];
            result += new;
            at = range.start + end;
        }
    }
    result + &body[at..]
}

/// Where names of tags are, without `#`.
fn places(body: &str) -> Vec<Range<usize>> {
    let mut found = vec![];
    let start = front_matter(body, &mut found);
    let mut fence: Option<&str> = None;
    let mut at = start;
    for line in body[start..].split_inclusive('\n') {
        let trimmed = line.trim_start();
        let marker = ["```", "~~~"].into_iter().find(|m| trimmed.starts_with(m));
        match (fence, marker) {
            (None, Some(_)) => fence = marker,
            (Some(open), Some(close)) if open == close => fence = None,
            (None, None) => in_line(line, at, &mut found),
            _ => {}
        }
        at += line.len();
    }
    found
}

fn in_line(line: &str, at: usize, found: &mut Vec<Range<usize>>) {
    for (hash, _) in line.match_indices('#') {
        let before = &line[..hash];
        // `**#tag**` is a tag too.
        let outside = before.trim_end_matches(['*', '_', '~']);
        if !outside.is_empty() && !outside.ends_with(char::is_whitespace) {
            continue;
        }
        let in_code = before.matches('`').count() % 2 == 1 && line[hash..].contains('`');
        let in_link = before
            .rfind("[[")
            .is_some_and(|open| !before[open..].contains("]]"));
        if in_code || in_link {
            continue;
        }
        let mut tag = name(&line[hash + 1..]);
        if outside.len() < before.len() {
            tag = tag.trim_end_matches('_');
        }
        if !tag.is_empty() {
            found.push(at + hash + 1..at + hash + 1 + tag.len());
        }
    }
}

/// Reads `tags: a, b`, `tags: [a, b]` and a list under `tags:`. Returns where the text begins.
fn front_matter(body: &str, found: &mut Vec<Range<usize>>) -> usize {
    let Some(rest) = body.strip_prefix("---\n") else {
        return 0;
    };
    let mut at = body.len() - rest.len();
    let mut inside = vec![];
    let mut list = false;
    for line in rest.split_inclusive('\n') {
        let start = at;
        at += line.len();
        if line.trim_end() == "---" {
            found.append(&mut inside);
            return at;
        }
        let key = ["tags:", "tag:"].into_iter().find(|key| line.starts_with(key));
        let skipped = match key {
            Some(key) => key.len(),
            None if list && line.trim_start().starts_with("- ") => 0,
            None => {
                list = false;
                continue;
            }
        };
        list = true;
        let mut from = start + skipped;
        for part in line[skipped..].split([',', '[', ']', ' ', '"', '\'', '\n', '\r']) {
            if let Some(tag) = check_tag(part) {
                let shift = part.len() - tag.len();
                inside.push(from + shift..from + part.len());
            }
            from += part.len() + 1;
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_tags_where_people_mean_them() {
        let body = "#План a #work/plans, **#bold** _#it_ #план\n# Title #in-title\n\
            no#tag #1 #2025 `#code` [[Page #x]] [a](#anchor) \\#escaped #a//b #tail/ #мой_тег\n\
            ```\n#fenced\n```\n- #list";
        let expected = [
            "План",
            "work/plans",
            "bold",
            "it",
            "in-title",
            "tail",
            "мой_тег",
            "list",
        ];
        assert_eq!(tags(body), expected);
    }

    #[test]
    fn reads_front_matter() {
        let body = "---\ntitle: x\ntags: [one, \"two\"]\n---\n#three";
        assert_eq!(tags(body), ["one", "two", "three"]);
        let body = "---\ntags:\n  - one\n  - '#two/in'\nother:\n  - no\n---\n";
        assert_eq!(tags(body), ["one", "two/in"]);
        assert_eq!(tags("---\ntags: one\nnever closed"), Vec::<String>::new());
    }

    #[test]
    fn renames_with_what_is_inside() {
        let body = "---\ntags: [work, other]\n---\n#Work #work/plans #workshop `#work` no#work";
        assert_eq!(
            rename_tag(body, "work", "дела/мои"),
            "---\ntags: [дела/мои, other]\n---\n#дела/мои #дела/мои/plans #workshop `#work` no#work"
        );
        assert_eq!(rename_tag("#a/b/c #a", "A/b", "x"), "#x/c #a");
    }

    #[test]
    fn checks_names() {
        assert_eq!(check_tag(" #Мой-тег/1 "), Some("Мой-тег/1"));
        for bad in ["", "#", "12", "a b", "a//b", "/a", "a#b"] {
            assert_eq!(check_tag(bad), None, "{bad}");
        }
    }
}
