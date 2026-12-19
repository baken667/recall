//! Compares the tokens spent on a search answer with reading the right page whole.
//! Usage: tokens <folder with .md files> <questions.tsv> [budget]
//! Questions are `query <tab> page title <tab> text the answer must contain`.

use std::{path::Path, sync::Arc};

use anyhow::{Context, Result};
use object_store::memory::InMemory;
use recall_engine::{Engine, NewPage, SEARCH_BUDGET, tokens};
use recall_storage::Workspace;

fn median(mut values: Vec<f64>) -> f64 {
    values.sort_by(f64::total_cmp);
    (values[(values.len() - 1) / 2] + values[values.len() / 2]) / 2.0
}

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let [_, folder, questions, rest @ ..] = args.as_slice() else {
        anyhow::bail!("see the usage in the source")
    };
    let budget = rest.first().map_or(Ok(SEARCH_BUDGET), |b| b.parse())?;

    let mut pages = vec![];
    for entry in std::fs::read_dir(folder)? {
        let path = entry?.path();
        if path.extension().is_some_and(|e| e == "md") {
            let title = path
                .file_stem()
                .context("no name")?
                .to_string_lossy()
                .into_owned();
            pages.push((title, std::fs::read_to_string(path)?));
        }
    }
    let dir = tempfile::tempdir()?;
    let ws = Workspace::new(Arc::new(InMemory::new()), "eval");
    let engine = Engine::open(ws, &Path::new(dir.path()).join("i.sqlite")).await?;
    println!("{} pages, search budget {budget}", pages.len());
    let new = pages.iter().map(|(title, text)| NewPage {
        folder: String::new(),
        title: title.clone(),
        text: text.clone(),
    });
    engine.import(new.collect()).await?;

    let tokenizer = tiktoken_rs::o200k_base()?;
    let count = |text: &str| tokenizer.encode_ordinary(text).len();
    let (mut answered, mut total, mut savings, mut estimates) = (0, 0, vec![], vec![]);
    println!("{:<46}{:>7}{:>8}  in excerpts", "question", "page", "search");
    for line in std::fs::read_to_string(questions)?.lines() {
        let [query, title, expected] = line.split('\t').collect::<Vec<_>>()[..] else {
            anyhow::bail!("bad line: {line}")
        };
        let (_, page) = pages
            .iter()
            .find(|(t, _)| t == title)
            .with_context(|| format!("no page {title}"))?;
        assert!(page.contains(expected), "{title} does not contain {expected}");
        let found = engine.search(query, budget).await?;
        // The right words from a wrong page do not count.
        let hit = found
            .split("\n\n[")
            .any(|item| item.contains(title) && item.contains(expected));
        let (whole, spent) = (count(page), count(&found));
        total += 1;
        answered += usize::from(hit);
        savings.push(whole as f64 / spent as f64);
        estimates.push(tokens(&found) as f64 / spent as f64);
        println!(
            "{query:<46}{whole:>7}{spent:>8}  {}",
            if hit { "yes" } else { "NO" }
        );
    }
    println!("answered from excerpts: {answered} of {total}");
    println!("page / search tokens, median: {:.1}", median(savings));
    let (low, high) = estimates
        .iter()
        .fold((f64::MAX, 0.0_f64), |(l, h), e| (l.min(*e), h.max(*e)));
    println!(
        "our estimate / real tokens: {low:.2} to {high:.2}, median {:.2}",
        median(estimates)
    );
    Ok(())
}
