//! Fitting text into a token budget.

/// Rough token count: 0.8 to 1.4 of what a real tokenizer gives, usually a bit over.
/// Tokenizers differ between models, so shipping one would not be exact either.
pub fn tokens(text: &str) -> usize {
    let (mut ascii, mut other) = (0, 0);
    for c in text.chars() {
        if c.is_ascii() { ascii += 1 } else { other += 1 }
    }
    (ascii * 30 + other * 45_usize).div_ceil(100)
}

/// The longest beginning that fits.
pub fn cut(text: &str, budget: usize) -> &str {
    let (mut low, mut high) = (0, text.len());
    while low < high {
        let middle = text.ceil_char_boundary((low + high).div_ceil(2));
        if tokens(&text[..middle]) <= budget {
            low = middle
        } else {
            high = text.floor_char_boundary(middle - 1)
        }
    }
    &text[..low]
}

/// The part of a block around the words of the query.
pub fn excerpt(text: &str, budget: usize, matches: impl Fn(&str) -> usize) -> String {
    if tokens(text) <= budget {
        return text.to_owned();
    }
    let parts = sentences(text);
    let scores: Vec<_> = parts.iter().map(|part| matches(part)).collect();
    // The first of the best parts: later ones often repeat it.
    let best = (0..parts.len()).rev().max_by_key(|&n| scores[n]).unwrap_or(0);
    if tokens(parts[best]) > budget {
        return format!("{}…", cut(parts[best], budget).trim());
    }
    let (mut from, mut to) = (best, best + 1);
    loop {
        let size = |from: usize, to: usize| parts[from..to].iter().map(|p| tokens(p)).sum::<usize>();
        // Grow towards the more relevant neighbor, forwards if equal.
        let after = (to < parts.len() && size(from, to + 1) <= budget).then(|| scores[to]);
        let before = (from > 0 && size(from - 1, to) <= budget).then(|| scores[from - 1]);
        match (before, after) {
            (None, None) => break,
            (Some(b), Some(a)) if b > a => from -= 1,
            (Some(_), None) => from -= 1,
            _ => to += 1,
        }
    }
    let start = if from > 0 { "…" } else { "" };
    let end = if to < parts.len() { "…" } else { "" };
    format!("{start}{}{end}", parts[from..to].concat().trim())
}

/// Lines, and sentences within long lines. Joined together they give the text back.
fn sentences(text: &str) -> Vec<&str> {
    let mut result = vec![];
    for line in text.split_inclusive('\n') {
        let mut rest = line;
        while let Some(end) = [". ", "! ", "? ", "; "].iter().filter_map(|m| rest.find(m)).min() {
            let (sentence, tail) = rest.split_at(end + 2);
            result.push(sentence);
            rest = tail;
        }
        if !rest.is_empty() {
            result.push(rest);
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cut_respects_budget_and_characters() {
        let text = "ёж 🦔 hedgehog ".repeat(50);
        for budget in [0, 1, 2, 7, 100] {
            assert!(tokens(cut(&text, budget)) <= budget);
        }
        assert!(tokens(cut(&text, 100)) > 95);
        assert_eq!(cut("abc", 100), "abc");
    }

    #[test]
    fn excerpt_keeps_the_relevant_sentence() {
        let filler = "Ничего важного здесь нет. ".repeat(20);
        let text = format!("{filler}Лимит равен 300 секундам. {filler}");
        let found = excerpt(&text, 40, |part| part.contains("Лимит") as usize);
        assert!(found.contains("300 секундам") && tokens(&found) <= 42, "{found}");
        assert!(found.starts_with('…') && found.ends_with('…'));
        assert_eq!(sentences(&text).concat(), text);
    }
}
