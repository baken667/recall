use std::sync::Arc;

use object_store::memory::InMemory;
use recall_engine::{Engine, tokens};
use recall_storage::Workspace;

struct Base {
    engine: Engine,
    ws: Workspace,
    _dir: tempfile::TempDir,
}

async fn base() -> Base {
    let ws = Workspace::new(Arc::new(InMemory::new()), "w");
    let dir = tempfile::tempdir().unwrap();
    let engine = Engine::open(ws.clone(), &dir.path().join("i.sqlite"))
        .await
        .unwrap();
    Base {
        engine,
        ws,
        _dir: dir,
    }
}

/// The id inside the first square brackets.
fn id(answer: &str) -> &str {
    answer.split(['[', ']', '#']).nth(1).unwrap()
}

#[tokio::test]
async fn search_then_read_then_edit() {
    let Base { engine, .. } = base().await;
    let text =
        "# Сервер\n\nПорт по умолчанию 8080.\n\n## Таймаут\n\nОбрыв через 30 секунд.\n\n# Клиент\n\nНичего.";
    engine.write("Настройки", text).await.unwrap();

    let found = engine.search("таймаут обрыва", 600).await.unwrap();
    assert!(
        found.contains("› Сервер › Таймаут\nОбрыв через 30 секунд."),
        "{found}"
    );
    let reference = found.split(['[', ']']).nth(1).unwrap();
    assert!(engine.read(reference, 600).await.unwrap().contains("30 секунд"));

    let section = engine.read("настройки#1", 600).await.unwrap();
    assert!(section.contains("8080") && section.contains("30 секунд") && !section.contains("Ничего"));
    assert!(section.ends_with("#5)"), "{section}");

    engine.edit("Настройки", "30 секунд", "45 секунд").await.unwrap();
    let page = engine.read("Настройки", 600).await.unwrap();
    assert!(page.ends_with(&text.replace("30", "45")));
    assert!(engine.edit("Настройки", "нет такого", "x").await.is_err());
}

#[tokio::test]
async fn answers_stay_within_the_budget() {
    let Base { engine, .. } = base().await;
    let mut body = String::new();
    for n in 0..80 {
        body += &format!(
            "## Раздел {n}\n\n{}\n\n",
            "Обычный текст про поиск и токены. ".repeat(30)
        );
    }
    engine.write("Большая", &body).await.unwrap();
    for budget in [100, 300, 1000] {
        let found = engine.search("поиск токенов", budget).await.unwrap();
        assert!(tokens(&found) <= budget, "{} > {budget}", tokens(&found));
        // The header and the hint about what is next come on top.
        let outline = engine.read("Большая", budget).await.unwrap();
        assert!(outline.contains("Too long") && tokens(&outline) <= budget + 40);
        let part = engine.read("Большая#2-100", budget).await.unwrap();
        assert!(part.contains("(next: ") && tokens(&part) <= budget + 60, "{part}");
    }
}

#[tokio::test]
async fn relations_work_in_both_directions() {
    let Base { engine, .. } = base().await;
    engine.write("API", "Сервис.").await.unwrap();
    engine.write("Postgres", "База.").await.unwrap();
    engine.link("API", "depends on", "postgres").await.unwrap();
    engine.link("API", "owned by", "Команда").await.unwrap();
    assert_eq!(
        engine.link("api", "depends on", "Postgres").await.unwrap(),
        "Already linked."
    );
    let out = engine.links("API", 1).await.unwrap();
    assert!(
        out.contains("→ depends on: Postgres [") && out.contains("→ owned by: Команда no such page"),
        "{out}"
    );
    assert!(
        engine
            .links("Postgres", 1)
            .await
            .unwrap()
            .contains("← depends on: API [")
    );
    assert!(
        engine
            .read("API", 500)
            .await
            .unwrap()
            .ends_with("depends on:: [[Postgres]]\nowned by:: [[Команда]]")
    );
}

#[tokio::test]
async fn write_appends_and_delete_hides() {
    let Base { engine, .. } = base().await;
    let created = engine.write("C#", "один").await.unwrap();
    assert!(
        engine
            .write(id(&created), "два")
            .await
            .unwrap()
            .starts_with("Added")
    );
    assert!(engine.read("c#", 500).await.unwrap().ends_with("один\n\nдва"));
    engine.delete("C#").await.unwrap();
    assert!(engine.read("C#", 500).await.is_err());
    assert_eq!(engine.search("один", 500).await.unwrap(), "Nothing found.");
    assert!(engine.write("  ", "x").await.is_err());
}

#[tokio::test]
async fn same_titles_ask_for_an_id() {
    let Base { engine, .. } = base().await;
    engine
        .import(vec![new_page("Дубль", "a"), new_page("дубль", "b")])
        .await
        .unwrap();
    let error = engine.read("Дубль", 500).await.unwrap_err().to_string();
    assert!(error.contains("use an id"), "{error}");
    assert_eq!(
        engine.import(vec![new_page("ДУБЛЬ", "c")]).await.unwrap(),
        ["ДУБЛЬ"]
    );
}

#[tokio::test]
async fn frequent_edits_do_not_pile_up() {
    let Base { engine, ws, .. } = base().await;
    engine.write("Журнал", "начало").await.unwrap();
    for n in 0..120 {
        engine.write("Журнал", &format!("запись {n}")).await.unwrap();
    }
    assert!(ws.log(0).await.unwrap().len() < 55);
    let page = engine.read("Журнал", 5000).await.unwrap();
    assert!((0..120).all(|n| page.contains(&format!("запись {n}"))));
}

#[tokio::test]
async fn another_machine_starts_from_the_published_index() {
    let Base { engine, ws, _dir } = base().await;
    engine.write("A", "zebra").await.unwrap();
    engine.maintain().await.unwrap();
    engine.write("B", "giraffe").await.unwrap();
    let other = Engine::open(ws, &_dir.path().join("other.sqlite")).await.unwrap();
    assert!(other.search("zebra", 100).await.unwrap().contains("] A"));
    assert!(other.search("giraffe", 100).await.unwrap().contains("] B"));
}

#[tokio::test(flavor = "multi_thread")]
async fn many_processes_create_one_page() {
    let Base { ws, _dir, .. } = base().await;
    let mut tasks = tokio::task::JoinSet::new();
    for n in 0..12 {
        let (ws, cache) = (ws.clone(), _dir.path().join(format!("{n}.sqlite")));
        tasks.spawn(async move {
            let engine = Engine::open(ws, &cache).await.unwrap();
            engine.write("Общая", &format!("строка {n};")).await.unwrap();
        });
    }
    while let Some(result) = tasks.join_next().await {
        result.unwrap();
    }
    let engine = Engine::open(ws, &_dir.path().join("last.sqlite")).await.unwrap();
    assert_eq!(engine.list().await.unwrap().len(), 1);
    let page = engine.read("Общая", 2000).await.unwrap();
    assert!((0..12).all(|n| page.contains(&format!("строка {n};"))), "{page}");
}

#[tokio::test]
async fn a_deleted_title_can_be_used_again() {
    let Base { engine, .. } = base().await;
    for round in 0..3 {
        assert!(
            engine
                .write("План", &format!("круг {round}"))
                .await
                .unwrap()
                .starts_with("Created")
        );
        assert!(
            engine
                .read("План", 500)
                .await
                .unwrap()
                .ends_with(&format!("\n\nкруг {round}"))
        );
        engine.delete("План").await.unwrap();
    }
}

#[tokio::test]
async fn rename_moves_links_and_frees_the_old_title() {
    let Base { engine, .. } = base().await;
    let engine = engine.with_max_age(std::time::Duration::from_secs(60));
    let id = engine.create_page("", "Старое").await.unwrap().id;
    engine.write("Старое", "сам [[старое]]").await.unwrap();
    engine
        .write("Другая", "см. [[Старое|тут]], [[Старое 2]]")
        .await
        .unwrap();
    assert!(!engine.rename(&id, "ДРУГАЯ").await.unwrap());
    assert!(engine.rename(&id, "Новое").await.unwrap());
    assert!(
        engine
            .read("Другая", 500)
            .await
            .unwrap()
            .ends_with("см. [[Новое|тут]], [[Старое 2]]")
    );
    assert!(
        engine
            .read("Новое", 500)
            .await
            .unwrap()
            .ends_with("сам [[Новое]]")
    );
    assert!(engine.links("Новое", 1).await.unwrap().contains("← Другая"));
    assert_eq!(engine.create_page("", "Старое").await.unwrap().title, "Старое");
    assert_eq!(engine.create_page("", "Новое").await.unwrap().title, "Новое 2");
    assert!(engine.rename(&id, "новое").await.unwrap());
}

#[tokio::test]
async fn editor_updates_merge_and_stay_in_their_lane() {
    let Base { engine, .. } = base().await;
    let id = engine.create_page("", "Страница").await.unwrap().id;
    let open = async || recall_core::Doc::from_parts(&[engine.snapshot(&id).await.unwrap()]).unwrap();
    let (one, two) = (open().await, open().await);
    let save = |doc: &recall_core::Doc, text: &str| {
        let before = doc.version();
        doc.set_body(text).unwrap();
        doc.updates_since(&before).unwrap()
    };
    engine.apply(&id, save(&one, "первый")).await.unwrap();
    engine.apply(&id, save(&two, "второй")).await.unwrap();
    let body = engine.page(&id).await.unwrap().unwrap().body;
    assert!(body.contains("первый") && body.contains("второй"), "{body}");

    assert!(engine.apply(&id, b"garbage".to_vec()).await.is_err());
    let doc = open().await;
    let before = doc.version();
    doc.delete().unwrap();
    assert!(
        engine
            .apply(&id, doc.updates_since(&before).unwrap())
            .await
            .is_err()
    );
    let doc = open().await;
    let before = doc.version();
    doc.set_title("Чужое").unwrap();
    assert!(
        engine
            .apply(&id, doc.updates_since(&before).unwrap())
            .await
            .is_err()
    );
    assert_eq!(engine.page(&id).await.unwrap().unwrap().title, "Страница");
}

fn new_page(title: &str, text: &str) -> recall_engine::NewPage {
    recall_engine::NewPage {
        folder: String::new(),
        title: title.into(),
        text: text.into(),
    }
}

#[tokio::test]
async fn folders_survive_edits_and_merge_when_deleted() {
    let Base { engine, .. } = base().await;
    engine.write_in("a/a", "Inner", "x").await.unwrap();
    engine.write_in("a", "Outer", "y").await.unwrap();
    engine.write_in("elsewhere", "Outer", "more").await.unwrap();
    engine.delete_folder("a").await.unwrap();
    assert_eq!(engine.folders().await.unwrap(), ["a"]);
    let folders = async || {
        let list = engine.list().await.unwrap();
        list.into_iter().map(|p| p.folder).collect::<Vec<_>>()
    };
    assert_eq!(folders().await, ["a", ""]);
    engine.move_page("Inner", "").await.unwrap();
    // The empty folder stays until it is deleted.
    assert_eq!(engine.folders().await.unwrap(), ["a"]);
    engine.delete_folder("a").await.unwrap();
    assert!(engine.folders().await.unwrap().is_empty());
}

#[tokio::test]
async fn tags_narrow_the_search() {
    let base = base().await;
    let engine = &base.engine;
    engine
        .write("One", "Timeout is 30 seconds. #server/api")
        .await
        .unwrap();
    engine.write("Two", "Timeout is a word. #notes").await.unwrap();
    engine
        .write("Three", "Nothing here. #Server #notes")
        .await
        .unwrap();

    let found = async |query: &str| {
        let pages = engine.find(query, 10).await.unwrap();
        pages.into_iter().map(|page| page.title).collect::<Vec<_>>()
    };
    assert_eq!(found("#server").await, ["One", "Three"]);
    assert_eq!(found("#server #notes").await, ["Three"]);
    assert_eq!(found("timeout #server").await, ["One"]);
    assert_eq!(found("#timeout #notes").await, ["Two"]);
    // A person sees results before the word is finished.
    assert_eq!(found("#server time").await, ["One"]);
    assert_eq!(engine.tags().await.unwrap(), "#notes 2\n#Server 1\n#server/api 1");
    let list = engine.search("#notes", 400).await.unwrap();
    assert!(list.contains("] Three #notes #Server\n["), "{list}");
    assert!(engine.search("# ", 1).await.unwrap().ends_with("and 2 more"));

    assert_eq!(engine.rename_tag("server", "#Сервер").await.unwrap(), 2);
    assert_eq!(found("#сервер/api").await, ["One"]);
    assert!(engine.rename_tag("notes", "two words").await.is_err());
}
