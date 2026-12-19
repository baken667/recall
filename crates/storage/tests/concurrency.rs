//! Runs in memory by default; set RECALL_TEST_S3=http://host:port to use a real S3 server.

use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use object_store::{
    ObjectStore,
    aws::AmazonS3Builder,
    memory::InMemory,
    throttle::{ThrottleConfig, ThrottledStore},
};
use recall_core::Doc;
use recall_storage::{Policy, Workspace, now_ms};
use ulid::Ulid;

/// Any number of updates is enough, so recent entries are folded too.
const EVERYTHING: Policy = Policy {
    before_ms: 0,
    max_updates: 1,
};

fn workspace() -> Workspace {
    let store: Arc<dyn ObjectStore> = match std::env::var("RECALL_TEST_S3") {
        Ok(endpoint) => Arc::new(
            AmazonS3Builder::from_env()
                .with_endpoint(endpoint)
                .with_allow_http(true)
                .with_bucket_name("recall")
                .build()
                .unwrap(),
        ),
        // Instant listings would hide races between two requests of one read.
        Err(_) => {
            let slow = ThrottleConfig {
                wait_list_per_call: Duration::from_millis(3),
                ..Default::default()
            };
            Arc::new(ThrottledStore::new(InMemory::new(), slow))
        }
    };
    Workspace::new(store, &format!("test{}", Ulid::generate()))
}

/// Each writer keeps its own replica, as a browser tab would.
async fn write(ws: Workspace, base: Vec<u8>, writer: usize, count: usize, acked: Arc<Mutex<Vec<String>>>) {
    let doc = Doc::from_parts(&[base]).unwrap();
    for n in 0..count {
        let before = doc.version();
        let mark = format!("<{writer}:{n}>");
        doc.append(&mark).unwrap();
        ws.append("d1", doc.updates_since(&before).unwrap())
            .await
            .unwrap();
        acked.lock().unwrap().push(mark);
        tokio::time::sleep(Duration::from_millis(3)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_acknowledged_is_ever_lost() {
    const WRITERS: usize = 8;
    const UPDATES: usize = 40;
    let ws = workspace();
    let base = Doc::new("t", "").unwrap().snapshot().unwrap();
    ws.put_snapshot("d1", base.clone()).await.unwrap();

    let acked = Arc::new(Mutex::new(vec![]));
    let running = Arc::new(AtomicBool::new(true));
    let mut background = vec![];
    // Two competing compactions without any retention: the worst case.
    for _ in 0..2 {
        let (ws, running) = (ws.clone(), running.clone());
        background.push(tokio::spawn(async move {
            let mut merged = 0;
            while running.load(Ordering::Relaxed) {
                merged += ws.compact(EVERYTHING).await.unwrap().entries;
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            merged
        }));
    }
    // A reader must see everything acknowledged before it started.
    for _ in 0..2 {
        let (ws, running, acked) = (ws.clone(), running.clone(), acked.clone());
        background.push(tokio::spawn(async move {
            let mut reads = 0;
            while running.load(Ordering::Relaxed) {
                let expected = acked.lock().unwrap().clone();
                let body = ws.load("d1").await.unwrap().doc.body();
                for mark in expected {
                    assert!(body.contains(&mark), "{mark} is missing");
                }
                reads += 1;
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
            reads
        }));
    }
    let writers: Vec<_> = (0..WRITERS)
        .map(|w| tokio::spawn(write(ws.clone(), base.clone(), w, UPDATES, acked.clone())))
        .collect();
    for writer in writers {
        writer.await.unwrap();
    }
    running.store(false, Ordering::Relaxed);
    for task in background {
        assert!(task.await.unwrap() > 0, "a background task did no work");
    }

    ws.compact(EVERYTHING).await.unwrap();
    assert!(ws.log(0).await.unwrap().iter().all(|e| e.notice));
    let body = ws.load("d1").await.unwrap().doc.body();
    assert_eq!(body.matches('<').count(), WRITERS * UPDATES);
}

#[tokio::test]
async fn compaction_waits_for_a_missing_dependency() {
    let ws = workspace();
    let doc = Doc::new("t", "a").unwrap();
    ws.put_snapshot("d1", doc.snapshot().unwrap()).await.unwrap();
    let v0 = doc.version();
    doc.append("b").unwrap();
    let late = doc.updates_since(&v0).unwrap();
    let v1 = doc.version();
    doc.append("c").unwrap();
    ws.append("d1", doc.updates_since(&v1).unwrap()).await.unwrap();

    let result = ws.compact(EVERYTHING).await.unwrap();
    assert_eq!((result.docs, result.skipped), (0, 1));
    ws.append("d1", late).await.unwrap();
    assert_eq!(ws.compact(EVERYTHING).await.unwrap().docs, 1);
    assert_eq!(ws.load("d1").await.unwrap().doc.body(), "abc");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_invite_is_used_once() {
    let ws = workspace();
    let attempts = (0..50).map(|i| {
        let ws = ws.clone();
        tokio::spawn(async move { ws.create_once("invites/x", vec![i]).await.unwrap() })
    });
    let wins = futures::future::join_all(attempts)
        .await
        .into_iter()
        .filter(|won| *won.as_ref().unwrap())
        .count();
    assert_eq!(wins, 1);
}

/// Without an old snapshot there is no 404 to warn a reader that listed things
/// in the wrong order, so only the order itself protects it.
#[tokio::test]
async fn a_new_page_is_readable_during_its_first_compaction() {
    let ws = workspace();
    for n in 0..60 {
        let id = format!("d{n}");
        ws.append(&id, Doc::new("t", "text").unwrap().snapshot().unwrap())
            .await
            .unwrap();
        let read = async {
            tokio::time::sleep(Duration::from_micros(200 * n)).await;
            ws.load(&id).await.unwrap().doc.body()
        };
        let (compacted, body) = tokio::join!(ws.compact(EVERYTHING), read);
        assert_eq!((compacted.unwrap().docs, body.as_str()), (1, "text"));
    }
}

#[tokio::test]
async fn compacts_by_count_or_age_and_clears_old_notices() {
    let ws = workspace();
    let doc = Doc::new("t", "").unwrap();
    ws.put_snapshot("d1", doc.snapshot().unwrap()).await.unwrap();
    for _ in 0..5 {
        let before = doc.version();
        doc.append("x").unwrap();
        ws.append("d1", doc.updates_since(&before).unwrap())
            .await
            .unwrap();
    }
    let run = async |before_ms, max_updates| {
        ws.compact(Policy {
            before_ms,
            max_updates,
        })
        .await
        .unwrap()
        .entries
    };
    assert_eq!(run(0, 6).await, 0);
    assert_eq!(run(0, 5).await, 5);
    let log = ws.log(0).await.unwrap();
    assert!(log.len() == 1 && log[0].notice);
    assert_eq!(run(now_ms() + 1, 100).await, 0);
    assert!(ws.log(0).await.unwrap().is_empty());
    assert_eq!(ws.load("d1").await.unwrap().doc.body(), "xxxxx");
}
