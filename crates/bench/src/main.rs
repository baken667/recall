//! Measures S3-only storage. Usage:
//!   recall-bench <docs> <latency-ms>
//! Needs RECALL_TEST_S3, AWS_ACCESS_KEY_ID and AWS_SECRET_ACCESS_KEY.
//! Latency is added to every request to imitate a remote bucket.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use anyhow::{Context, Result};
use futures::{StreamExt, TryStreamExt, stream};
use object_store::{
    ObjectStore,
    aws::AmazonS3Builder,
    throttle::{ThrottleConfig, ThrottledStore},
};
use recall_core::Doc;
use recall_index::Index;
use recall_storage::{Policy, Workspace, now_ms};
use ulid::Ulid;

/// Small deterministic generator, so that runs are comparable.
struct Random(u64);

impl Random {
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % limit as u64) as usize
    }

    /// Small numbers are far more likely, like common words in real text.
    fn skewed(&mut self, limit: usize) -> usize {
        let unit = self.below(1 << 20) as f64 / (1 << 20) as f64;
        ((limit as f64).powf(unit) - 1.0) as usize
    }
}

fn vocabulary(random: &mut Random) -> Vec<String> {
    let ru = [
        "ка", "но", "ре", "сто", "ли", "ва", "про", "ми", "ту", "де", "за", "гло", "ста", "фи", "ру",
    ];
    let en = [
        "ba", "ter", "con", "lo", "mi", "ser", "ve", "da", "ta", "pro", "ni", "ex", "ra", "sto", "qu",
    ];
    (0..30_000)
        .map(|n| {
            let parts = if n % 2 == 0 { &ru } else { &en };
            (0..2 + random.below(4))
                .map(|_| parts[random.below(parts.len())])
                .collect()
        })
        .collect()
}

/// About 4 KB of text: 12 blocks, two links, one unique fact.
fn page(n: usize, total: usize, words: &[String], random: &mut Random) -> (String, String) {
    let mut body = String::new();
    for block in 0..12 {
        for _ in 0..28 {
            body += &words[random.skewed(words.len())];
            body.push(' ');
        }
        match block {
            3 | 7 => body += &format!("[[Page {}]]", random.below(total)),
            5 => body += &format!("код{n}x"),
            _ => {}
        }
        body += "\n\n";
    }
    (format!("Page {n}"), body)
}

fn report(name: &str, started: Instant) {
    println!("{name:<34}{:>10.0} ms", started.elapsed().as_secs_f64() * 1000.0);
}

fn percentiles(name: &str, mut times: Vec<Duration>) {
    times.sort();
    let at = |share: f64| times[((times.len() - 1) as f64 * share) as usize].as_secs_f64() * 1000.0;
    println!("{name:<34}{:>10.2} ms  p95 {:.2} ms", at(0.5), at(0.95));
}

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let total: usize = args.get(1).context("number of documents")?.parse()?;
    let latency = Duration::from_millis(args.get(2).context("latency in ms")?.parse()?);

    let s3 = AmazonS3Builder::from_env()
        .with_endpoint(std::env::var("RECALL_TEST_S3")?)
        .with_allow_http(true)
        .with_bucket_name("recall")
        .build()?;
    let config = ThrottleConfig {
        wait_get_per_call: latency,
        wait_put_per_call: latency,
        // Not delayed: the wrapper would wait for every key, while S3 deletes 1000 per request.
        wait_delete_per_call: Duration::ZERO,
        wait_list_per_call: latency,
        ..Default::default()
    };
    let store: Arc<dyn ObjectStore> = Arc::new(ThrottledStore::new(s3, config));
    let ws = Workspace::new(store, &format!("bench{}", Ulid::generate()));
    let dir = tempfile::tempdir()?;

    println!("--- {total} documents, +{} ms per request", latency.as_millis());
    let mut random = Random(42);
    let words = vocabulary(&mut random);
    let mut text = 0;
    let mut snapshots = Vec::with_capacity(total);
    for n in 0..total {
        let (title, body) = page(n, total, &words, &mut random);
        text += body.len();
        snapshots.push((format!("d{n}"), Doc::new(&title, &body)?.snapshot()?));
    }
    let stored: usize = snapshots.iter().map(|(_, s)| s.len()).sum();
    println!(
        "text {:.1} MB, snapshots {:.1} MB",
        text as f64 / 1e6,
        stored as f64 / 1e6
    );

    let started = Instant::now();
    stream::iter(snapshots)
        .map(|(id, data)| {
            let ws = &ws;
            async move { ws.put_snapshot(&id, data).await }
        })
        .buffer_unordered(64)
        .try_collect::<Vec<_>>()
        .await?;
    report("import", started);

    let started = Instant::now();
    let mut index = Index::open(&dir.path().join("a.sqlite"))?;
    index.sync(&ws).await?;
    assert_eq!(index.doc_count()?, total as u64);
    report("index from scratch", started);

    let started = Instant::now();
    let packed = index.pack()?;
    println!("packed index {:.1} MB", packed.len() as f64 / 1e6);
    ws.put_index(recall_index::VERSION, packed).await?;
    report("pack and upload index", started);

    let cold_path = dir.path().join("b.sqlite");
    let started = Instant::now();
    let mut cold = Index::restore(&ws, &cold_path).await?;
    cold.sync(&ws).await?;
    let target = total / 2;
    assert_eq!(
        cold.search(&format!("код{target}x"), 5)?[0].doc,
        format!("d{target}")
    );
    report("cold start to first answer", started);
    println!(
        "index on disk {:.1} MB",
        std::fs::metadata(&cold_path)?.len() as f64 / 1e6
    );

    let timed = |name: &str, query: &mut dyn FnMut() -> String| -> Result<()> {
        let mut times = vec![];
        for _ in 0..200 {
            let query = query();
            let started = Instant::now();
            cold.search(&query, 10)?;
            times.push(started.elapsed());
        }
        percentiles(name, times);
        Ok(())
    };
    timed("search: unique fact", &mut || {
        format!("код{}x", random.below(total))
    })?;
    timed("search: three words", &mut || {
        (0..3)
            .map(|_| words[random.skewed(words.len())].clone())
            .collect::<Vec<_>>()
            .join(" ")
    })?;
    timed("search: three most common words", &mut || words[..3].join(" "))?;

    let (mut writes, mut syncs) = (vec![], vec![]);
    for n in 0..20 {
        let id = format!("d{}", random.below(total));
        let doc = ws.load(&id).await?.doc;
        let before = doc.version();
        doc.append(&format!("правка{n}q"))?;
        let update = doc.updates_since(&before)?;
        let started = Instant::now();
        ws.append(&id, update).await?;
        writes.push(started.elapsed());
        let started = Instant::now();
        cold.sync(&ws).await?;
        syncs.push(started.elapsed());
        assert_eq!(cold.search(&format!("правка{n}q"), 1)?[0].doc, id);
    }
    percentiles("save an edit", writes);
    percentiles("see it on another instance", syncs);

    let doc = ws.load("d0").await?.doc;
    let mut updates = vec![];
    for _ in 0..1000 {
        let before = doc.version();
        doc.append("слово ")?;
        updates.push(doc.updates_since(&before)?);
    }
    stream::iter(updates)
        .map(|u| ws.append("d0", u))
        .buffer_unordered(64)
        .try_collect::<Vec<_>>()
        .await?;
    let started = Instant::now();
    ws.load("d0").await?;
    report("open a page with 1000 edits", started);
    let started = Instant::now();
    let merged = ws
        .compact(Policy {
            before_ms: now_ms() + 1,
            max_updates: 1,
        })
        .await?;
    assert_eq!((merged.entries, merged.skipped), (1020, 0));
    report("compact 1020 edits", started);
    let started = Instant::now();
    assert_eq!(ws.load("d0").await?.doc.body().matches("слово").count(), 1000);
    report("open it after compaction", started);

    let started = Instant::now();
    let mut late = Index::restore(&ws, &dir.path().join("c.sqlite")).await?;
    let synced = late
        .sync_at(&ws, now_ms() + 2 * recall_index::LOG_RETENTION_MS)
        .await?;
    assert!(synced.full);
    report("cold start, index a day old", started);
    Ok(())
}
