use std::{sync::Arc, time::Duration};

use object_store::{
    memory::InMemory,
    throttle::{ThrottleConfig, ThrottledStore},
};
use recall_core::Doc;
use recall_index::{Index, LOG_RETENTION_MS};
use recall_storage::{Policy, Workspace, now_ms};

async fn workspace(docs: &[(&str, &str, &str)]) -> Workspace {
    let ws = Workspace::new(Arc::new(InMemory::new()), "w");
    for (id, title, body) in docs {
        ws.put_snapshot(id, Doc::new(title, body).unwrap().snapshot().unwrap())
            .await
            .unwrap();
    }
    ws
}

async fn edit(ws: &Workspace, id: &str, text: &str) {
    let doc = ws.load(id).await.unwrap().doc;
    let before = doc.version();
    doc.append(text).unwrap();
    ws.append(id, doc.updates_since(&before).unwrap()).await.unwrap();
}

fn found(index: &Index, query: &str) -> Vec<String> {
    index
        .search(query, 10)
        .unwrap()
        .into_iter()
        .map(|h| h.doc)
        .collect()
}

#[tokio::test]
async fn finds_russian_and_english_word_forms() {
    let ws = workspace(&[
        ("a", "Серверы", "Настройка резервного копирования базы."),
        ("b", "Deploy", "Backups are running nightly."),
    ])
    .await;
    let mut index = Index::in_memory().unwrap();
    index.sync(&ws).await.unwrap();
    assert_eq!(found(&index, "резервные копирования"), ["a"]);
    assert_eq!(found(&index, "backup runs"), ["b"]);
    assert_eq!(found(&index, "\"' OR ("), Vec::<String>::new());
}

#[tokio::test]
async fn picks_up_only_what_changed() {
    let ws = workspace(&[("a", "A", "one"), ("b", "B", "two")]).await;
    let mut index = Index::in_memory().unwrap();
    let first = index.sync(&ws).await.unwrap();
    assert!(first.full && first.docs == 2);
    edit(&ws, "a", " zebra").await;
    let next = index.sync(&ws).await.unwrap();
    assert!(!next.full && next.docs == 1);
    assert_eq!(found(&index, "zebra"), ["a"]);
    assert_eq!(index.sync(&ws).await.unwrap().docs, 0);
}

#[tokio::test]
async fn wakes_up_after_the_log_was_compacted() {
    let ws = workspace(&[("a", "A", "one"), ("b", "B", "two")]).await;
    let mut index = Index::in_memory().unwrap();
    index.sync(&ws).await.unwrap();
    edit(&ws, "a", " zebra").await;
    let later = now_ms() + LOG_RETENTION_MS * 2;
    ws.compact(Policy {
        before_ms: later,
        max_updates: 1,
    })
    .await
    .unwrap();
    assert!(ws.log(0).await.unwrap().is_empty());
    let woke = index.sync_at(&ws, later).await.unwrap();
    assert!(woke.full && woke.docs == 1);
    assert_eq!(found(&index, "zebra"), ["a"]);
}

#[tokio::test]
async fn packed_index_survives_and_catches_up() {
    let ws = workspace(&[("a", "A", "one")]).await;
    let mut index = Index::in_memory().unwrap();
    index.sync(&ws).await.unwrap();
    ws.put_index(recall_index::VERSION, index.pack().unwrap())
        .await
        .unwrap();
    edit(&ws, "a", " zebra").await;

    let dir = tempfile::tempdir().unwrap();
    let mut cold = Index::restore(&ws, &dir.path().join("i.sqlite")).await.unwrap();
    assert_eq!(found(&cold, "one"), ["a"]);
    let synced = cold.sync(&ws).await.unwrap();
    assert!(!synced.full && synced.docs == 1);
    assert_eq!(found(&cold, "zebra"), ["a"]);
}

#[tokio::test]
async fn walks_the_graph_both_ways() {
    let ws = workspace(&[
        ("a", "A", "see [[B]]"),
        ("b", "B", "see [[C|c]]"),
        ("c", "C", "back to [[A]]"),
        ("d", "D", "[[C]]"),
    ])
    .await;
    let mut index = Index::in_memory().unwrap();
    index.sync(&ws).await.unwrap();
    let near = |depth| {
        let mut found = index.neighbors("b", depth, 10).unwrap();
        found.sort();
        found
            .into_iter()
            .map(|(id, far)| format!("{id}{far}"))
            .collect::<Vec<_>>()
    };
    assert_eq!(near(1), ["a1", "c1"]);
    assert_eq!(near(2), ["a1", "c1", "d2"]);
    assert_eq!(index.neighbors("b", 2, 2).unwrap().len(), 2);
}

#[tokio::test]
async fn edits_made_during_a_sync_are_not_missed() {
    // Slow listings widen the window between two requests of one sync.
    let slow = ThrottleConfig {
        wait_list_per_call: Duration::from_millis(4),
        ..Default::default()
    };
    let ws = Workspace::new(Arc::new(ThrottledStore::new(InMemory::new(), slow)), "w");
    for n in 0..60 {
        ws.put_snapshot(
            &format!("d{n}"),
            Doc::new("t", "start").unwrap().snapshot().unwrap(),
        )
        .await
        .unwrap();
    }
    let mut index = Index::in_memory().unwrap();
    index.sync(&ws).await.unwrap();
    let edits = async {
        for n in 0..60 {
            edit(&ws, &format!("d{n}"), " zebra").await;
        }
    };
    let syncs = async {
        for _ in 0..40 {
            assert!(!index.sync(&ws).await.unwrap().full);
        }
    };
    tokio::join!(edits, syncs);
    index.sync(&ws).await.unwrap();
    assert_eq!(index.search("zebra", 100).unwrap().len(), 60);
}

#[tokio::test]
async fn an_awake_index_learns_about_early_compaction() {
    let ws = workspace(&[("a", "A", "one")]).await;
    let mut index = Index::in_memory().unwrap();
    index.sync(&ws).await.unwrap();
    edit(&ws, "a", " zebra").await;
    ws.compact(Policy {
        before_ms: 0,
        max_updates: 1,
    })
    .await
    .unwrap();
    assert!(!index.sync(&ws).await.unwrap().full);
    assert_eq!(found(&index, "zebra"), ["a"]);
    assert_eq!(index.sync(&ws).await.unwrap().docs, 0);
}

#[tokio::test]
async fn deleted_pages_disappear_and_stay_cheap() {
    let ws = workspace(&[("a", "A", "zebra [[B]]"), ("b", "B", "two")]).await;
    let mut index = Index::in_memory().unwrap();
    index.sync(&ws).await.unwrap();
    let doc = ws.load("a").await.unwrap().doc;
    let before = doc.version();
    doc.delete().unwrap();
    ws.append("a", doc.updates_since(&before).unwrap()).await.unwrap();
    index.sync(&ws).await.unwrap();
    assert!(found(&index, "zebra").is_empty() && index.find("A").unwrap().is_empty());
    assert!(index.edges("b").unwrap().is_empty());
    let later = now_ms() + 2 * LOG_RETENTION_MS;
    ws.compact(Policy {
        before_ms: later,
        max_updates: 1,
    })
    .await
    .unwrap();
    index.sync_at(&ws, later).await.unwrap();
    let again = index.sync_at(&ws, later + 2 * LOG_RETENTION_MS).await.unwrap();
    assert!(again.full && again.docs == 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn two_processes_share_one_index_file() {
    let docs: Vec<_> = (0..20).map(|n| format!("d{n}")).collect();
    let ws = workspace(
        &docs
            .iter()
            .map(|id| (id.as_str(), "t", "start"))
            .collect::<Vec<_>>(),
    )
    .await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("i.sqlite");
    let syncs: Vec<_> = (0..3)
        .map(|_| {
            let (ws, path) = (ws.clone(), path.clone());
            tokio::spawn(async move {
                let mut index = Index::restore(&ws, &path).await.unwrap();
                for _ in 0..40 {
                    index.sync(&ws).await.unwrap();
                }
            })
        })
        .collect();
    for id in &docs {
        edit(&ws, id, " zebra").await;
    }
    for sync in syncs {
        sync.await.unwrap();
    }
    let mut index = Index::open(&path).unwrap();
    index.sync(&ws).await.unwrap();
    assert_eq!(index.search("zebra", 100).unwrap().len(), 20);
}

#[tokio::test]
async fn an_index_of_another_version_is_rebuilt() {
    let ws = workspace(&[("a", "A", "one")]).await;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("i.sqlite");
    let old = rusqlite::Connection::open(&path).unwrap();
    old.execute_batch("CREATE TABLE docs(x); PRAGMA user_version = 1;")
        .unwrap();
    drop(old);
    let mut index = Index::restore(&ws, &path).await.unwrap();
    index.sync(&ws).await.unwrap();
    assert_eq!(found(&index, "one"), ["a"]);
}

#[tokio::test]
async fn headings_help_to_find_their_text() {
    let ws = workspace(&[(
        "a",
        "Хостинг",
        "# Vercel\nЛимит 300 секунд.\n# Render\nЛимит 15 минут.",
    )])
    .await;
    let mut index = Index::in_memory().unwrap();
    index.sync(&ws).await.unwrap();
    let hit = index.search("лимиты vercel", 1).unwrap().remove(0);
    assert_eq!(
        (hit.path.as_str(), hit.text.as_str()),
        ("Vercel", "Лимит 300 секунд.")
    );
}
