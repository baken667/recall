//! A bucket may be far away. Every request to it that has to wait for the previous one costs a
//! whole trip, so these tests count trips.

use std::{sync::Arc, time::Duration};

use object_store::{
    memory::InMemory,
    throttle::{ThrottleConfig, ThrottledStore},
};
use recall_core::Doc;
use recall_engine::Engine;
use recall_storage::Workspace;
use tokio::time::Instant;

const TRIP: Duration = Duration::from_secs(1);

/// The clock of the tests is stopped and jumps over every wait.
async fn trips<T>(work: impl Future<Output = anyhow::Result<T>>) -> (u64, T) {
    let start = Instant::now();
    let result = work.await.unwrap();
    (start.elapsed().as_secs(), result)
}

async fn far_away(dir: &tempfile::TempDir) -> Engine {
    let config = ThrottleConfig {
        wait_delete_per_call: TRIP,
        wait_get_per_call: TRIP,
        wait_list_per_call: TRIP,
        wait_list_with_delimiter_per_call: TRIP,
        wait_put_per_call: TRIP,
        ..Default::default()
    };
    let store = Arc::new(ThrottledStore::new(InMemory::new(), config));
    let engine = Engine::open(Workspace::new(store, "main"), &dir.path().join("index.sqlite"))
        .await
        .unwrap();
    engine.with_max_age(Duration::from_secs(1))
}

fn typed(snapshot: &[u8], text: &str) -> Vec<u8> {
    let doc = Doc::from_parts(&[snapshot.to_vec()]).unwrap();
    let before = doc.version();
    doc.set_body(text).unwrap();
    doc.updates_since(&before).unwrap()
}

#[tokio::test(start_paused = true)]
async fn few_trips() {
    let dir = tempfile::tempdir().unwrap();
    let engine = far_away(&dir).await;
    engine.list().await.unwrap();

    let (create, page) = trips(engine.create_page("", "Plan")).await;
    let (list, _) = trips(engine.list()).await;
    let (open, snapshot) = trips(engine.snapshot(&page.id)).await;
    let (save, ()) = trips(engine.apply(&page.id, typed(&snapshot, "first"))).await;
    let (read, read_page) = trips(engine.page(&page.id)).await;
    assert_eq!(read_page.unwrap().body, "first");
    let (reopen, snapshot) = trips(engine.snapshot(&page.id)).await;
    assert_eq!(Doc::from_parts(&[snapshot]).unwrap().body(), "first");
    assert_eq!([create, list, open, save, read, reopen], [2, 0, 0, 1, 0, 0]);
}

#[tokio::test]
async fn copies_in_memory_do_not_hide_what_others_wrote() {
    let store = Arc::new(InMemory::new());
    let dirs = [tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap()];
    let open = async |dir: &tempfile::TempDir| {
        let ws = Workspace::new(store.clone(), "main");
        Engine::open(ws, &dir.path().join("index.sqlite")).await.unwrap()
    };
    let (ours, theirs) = (open(&dirs[0]).await, open(&dirs[1]).await);
    let body = |snapshot: Vec<u8>| Doc::from_parts(&[snapshot]).unwrap().body();

    let page = ours.create_page("", "Plan").await.unwrap();
    let opened = ours.snapshot(&page.id).await.unwrap();
    theirs.write("Plan", "from the other server").await.unwrap();
    let both = ours.snapshot(&page.id).await.unwrap();
    assert_eq!(body(both.clone()), "from the other server");

    // Based on what only the other server has had in memory, and on an older copy.
    let text = "from the other server, continued";
    theirs.apply(&page.id, typed(&both, text)).await.unwrap();
    let next = theirs.snapshot(&page.id).await.unwrap();
    ours.apply(&page.id, typed(&next, &format!("{text} again")))
        .await
        .unwrap();
    ours.apply(&page.id, typed(&opened, "old copy ")).await.unwrap();
    for engine in [&ours, &theirs] {
        let page = engine.page(&page.id).await.unwrap().unwrap();
        assert!(
            page.body.contains("continued again") && page.body.contains("old copy"),
            "{}",
            page.body
        );
    }

    theirs.delete("Plan").await.unwrap();
    assert!(ours.page(&page.id).await.unwrap().is_none());
}
