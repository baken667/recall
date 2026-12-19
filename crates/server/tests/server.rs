#[path = "support/idp.rs"]
mod idp;

use std::{collections::HashMap, sync::Arc};

use object_store::memory::InMemory;
use openidconnect::reqwest::{self, Method, StatusCode, redirect::Policy};
use recall_core::Doc;
use recall_server::{App, router, settings::Settings};
use serde_json::{Value, json};
use tokio::net::TcpListener;

const PNG: &[u8] = &[0x89, b'P', b'N', b'G', 1, 2, 3];

struct Server {
    origin: String,
    setup: Option<String>,
    _dir: tempfile::TempDir,
}

async fn start(extra: &[(&str, &str)]) -> Server {
    let provider = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let issuer = format!("http://{}", provider.local_addr().unwrap());
    tokio::spawn(idp::serve(provider));

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let mut vars = HashMap::from([
        ("RECALL_URL", origin.clone()),
        ("OIDC_ISSUER", issuer),
        ("OIDC_CLIENT_ID", "recall".into()),
    ]);
    vars.extend(extra.iter().map(|(k, v)| (*k, v.to_string())));
    let settings = Settings::parse(|name| vars.get(name).cloned()).unwrap();

    let store = Arc::new(InMemory::new());
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().to_owned();
    let app = App::new(settings, store, "main", move |project| Ok(cache.join(project)))
        .await
        .unwrap();
    let setup = app.setup_link().await.unwrap();
    tokio::spawn(async move { axum::serve(listener, router(app)).await.unwrap() });
    Server {
        origin,
        setup,
        _dir: dir,
    }
}

/// Pages and files belong to a project, `main` unless it is named.
fn scoped(path: &str) -> String {
    let content = [
        "/pages", "/search", "/files", "/folders", "/import", "/export", "/links", "/tags",
    ]
    .iter()
    .any(|p| path.starts_with(p) && !path.starts_with("/import-"));
    if content {
        format!("/projects/main{path}")
    } else {
        path.into()
    }
}

/// A browser: keeps cookies, follows nothing on its own.
struct Browser {
    http: reqwest::Client,
    origin: String,
    cookies: HashMap<String, String>,
}

impl Browser {
    fn new(server: &Server) -> Self {
        let http = reqwest::Client::builder()
            .redirect(Policy::none())
            .build()
            .unwrap();
        Self {
            http,
            origin: server.origin.clone(),
            cookies: HashMap::new(),
        }
    }

    async fn go(&mut self, url: &str) -> reqwest::Response {
        let jar = self
            .cookies
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join("; ");
        let response = self.http.get(url).header("cookie", jar).send().await.unwrap();
        for cookie in response.headers().get_all("set-cookie") {
            let (name, value) = cookie
                .to_str()
                .unwrap()
                .split(';')
                .next()
                .unwrap()
                .split_once('=')
                .unwrap();
            self.cookies.insert(name.into(), value.into());
        }
        response
    }

    /// Returns where the person ends up.
    async fn sign_in(&mut self, email: &str, query: &str) -> String {
        let to = |r: &reqwest::Response| r.headers()["location"].to_str().unwrap().to_owned();
        let provider = to(&self.go(&format!("{}/auth/login?{query}", self.origin)).await);
        let approve = format!(
            "{}&email={email}&name=N",
            provider.replace("/authorize?", "/approve?")
        );
        let callback = to(&self.go(&approve).await);
        to(&self.go(&callback).await)
    }

    async fn call(&self, method: Method, path: &str, body: Option<Value>) -> (StatusCode, Value) {
        let body = body.map(|b| ("application/json", b.to_string().into_bytes()));
        let (status, bytes) = self.raw(method, path, body).await;
        (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
    }

    async fn raw(&self, method: Method, path: &str, body: Option<(&str, Vec<u8>)>) -> (StatusCode, Vec<u8>) {
        let jar = self
            .cookies
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join("; ");
        let url = format!("{}/v1{}", self.origin, scoped(path));
        let mut request = self
            .http
            .request(method, url)
            .header("cookie", jar)
            .header("origin", &self.origin);
        if let Some((kind, body)) = body {
            request = request.header("content-type", kind).body(body);
        }
        let response = request.send().await.unwrap();
        (response.status(), response.bytes().await.unwrap().to_vec())
    }

    async fn get(&self, path: &str) -> (StatusCode, Value) {
        self.call(Method::GET, path, None).await
    }

    async fn post(&self, path: &str, body: Value) -> (StatusCode, Value) {
        self.call(Method::POST, path, Some(body)).await
    }

    async fn write(&self, base: &str, id: &str, text: &str) -> StatusCode {
        let (_, snapshot) = self
            .raw(Method::GET, &format!("{base}/pages/{id}/doc"), None)
            .await;
        let doc = Doc::from_parts(&[snapshot]).unwrap();
        let before = doc.version();
        doc.set_body(text).unwrap();
        let update = ("application/octet-stream", doc.updates_since(&before).unwrap());
        self.raw(Method::POST, &format!("{base}/pages/{id}/updates"), Some(update))
            .await
            .0
    }
}

async fn admin(server: &Server) -> Browser {
    let mut browser = Browser::new(server);
    let query = server.setup.as_ref().unwrap().split_once('?').unwrap().1;
    assert_eq!(browser.sign_in("admin@example.com", query).await, "/");
    browser
}

async fn member(server: &Server, admin: &Browser, email: &str, role: &str) -> Browser {
    let (_, invite) = admin.post("/invites", json!({ "role": role })).await;
    let mut browser = Browser::new(server);
    let query = format!("invite={}", invite["code"].as_str().unwrap());
    assert_eq!(browser.sign_in(email, &query).await, "/");
    browser
}

#[tokio::test]
async fn the_setup_link_makes_only_the_first_admin() {
    let server = start(&[]).await;
    let admin = admin(&server).await;
    assert_eq!(admin.get("/me").await.1["role"], "admin");

    let query = server.setup.as_ref().unwrap().split_once('?').unwrap().1;
    let mut other = Browser::new(&server);
    assert_eq!(
        other.sign_in("eve@example.com", query).await,
        "/?problem=bad_invite"
    );
    assert_eq!(
        other.sign_in("eve@example.com", "").await,
        "/?problem=invite_needed"
    );
    assert_eq!(other.get("/pages").await.0, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn invites_work_once_and_for_the_right_person() {
    let server = start(&[]).await;
    let admin = admin(&server).await;
    let (_, invite) = admin
        .post(
            "/invites",
            json!({ "role": "editor", "email": "Bob@example.com" }),
        )
        .await;
    let query = format!("invite={}", invite["code"].as_str().unwrap());
    let mut eve = Browser::new(&server);
    assert_eq!(
        eve.sign_in("eve@example.com", &query).await,
        "/?problem=bad_invite"
    );
    assert_eq!(
        eve.sign_in("bob@example.com&unverified=1", &query).await,
        "/?problem=bad_invite"
    );
    let mut bob = Browser::new(&server);
    assert_eq!(
        bob.sign_in("bob@example.com", &format!("{query}&next=/p/x"))
            .await,
        "/p/x"
    );
    assert_eq!(bob.get("/me").await.1["role"], "editor");
    assert_eq!(admin.get("/invites").await.1, json!([]));

    let (_, invite) = admin.post("/invites", json!({ "role": "viewer" })).await;
    let query = format!("invite={}", invite["code"].as_str().unwrap());
    let (mut one, mut two) = (Browser::new(&server), Browser::new(&server));
    let ends = tokio::join!(
        one.sign_in("one@example.com", &query),
        two.sign_in("two@example.com", &query)
    );
    assert_eq!(
        [&ends.0, &ends.1].iter().filter(|end| **end == "/").count(),
        1,
        "{ends:?}"
    );
}

#[tokio::test]
async fn signup_by_domain_needs_a_verified_address() {
    let server = start(&[("RECALL_SIGNUP", "domain:example.com")]).await;
    let mut browser = Browser::new(&server);
    assert_eq!(browser.sign_in("a@evil.com", "").await, "/?problem=invite_needed");
    assert_eq!(
        browser.sign_in("a@notexample.com", "").await,
        "/?problem=invite_needed"
    );
    assert_eq!(
        browser.sign_in("a@example.com&unverified=1", "").await,
        "/?problem=invite_needed"
    );
    assert_eq!(browser.sign_in("a@example.com", "next=//evil.com").await, "/");
    assert_eq!(browser.get("/me").await.1["role"], "viewer");
}

#[tokio::test]
async fn roles_limit_what_people_can_do() {
    let server = start(&[]).await;
    let admin = admin(&server).await;
    let editor = member(&server, &admin, "ed@example.com", "editor").await;
    let viewer = member(&server, &admin, "vi@example.com", "viewer").await;

    let (_, page) = editor.post("/pages", json!({ "title": "План" })).await;
    let id = page["id"].as_str().unwrap();
    assert_eq!(editor.write("", id, "текст").await, StatusCode::NO_CONTENT);
    assert_eq!(viewer.get("/search?q=тексты").await.1[0]["id"], id);

    let forbidden = StatusCode::FORBIDDEN;
    assert_eq!(viewer.write("", id, "взлом").await, forbidden);
    assert_eq!(viewer.post("/pages", json!({ "title": "x" })).await.0, forbidden);
    assert_eq!(
        viewer.call(Method::DELETE, &format!("/pages/{id}"), None).await.0,
        forbidden
    );
    assert_eq!(
        viewer
            .post("/shares", json!({ "project": "main", "page": id }))
            .await
            .0,
        forbidden
    );
    assert_eq!(
        viewer
            .raw(Method::POST, "/files", Some(("image/png", PNG.to_vec())))
            .await
            .0,
        forbidden
    );
    for path in ["/users", "/invites"] {
        assert_eq!(editor.get(path).await.0, forbidden);
    }
    assert_eq!(
        editor.post("/invites", json!({ "role": "admin" })).await.0,
        forbidden
    );
    assert_eq!(
        editor
            .post("/shares", json!({ "project": "main", "page": null }))
            .await
            .0,
        forbidden
    );

    let viewer_id = viewer.get("/me").await.1["id"].as_str().unwrap().to_owned();
    let block = admin
        .call(
            Method::PATCH,
            &format!("/users/{viewer_id}"),
            Some(json!({ "disabled": true })),
        )
        .await;
    assert_eq!(block.0, StatusCode::OK);
    assert_eq!(viewer.get("/pages").await.0, StatusCode::UNAUTHORIZED);
    let own = admin.get("/me").await.1["id"].as_str().unwrap().to_owned();
    let demote = admin
        .call(
            Method::PATCH,
            &format!("/users/{own}"),
            Some(json!({ "role": "viewer" })),
        )
        .await;
    assert_eq!(demote.0, StatusCode::CONFLICT);
}

#[tokio::test]
async fn a_link_opens_one_page_and_nothing_else() {
    let server = start(&[]).await;
    let admin = admin(&server).await;
    let id = |page: (StatusCode, Value)| page.1["id"].as_str().unwrap().to_owned();
    let open = id(admin.post("/pages", json!({ "title": "Открытая" })).await);
    let secret = id(admin.post("/pages", json!({ "title": "Секрет" })).await);
    let upload = |data: Vec<u8>| admin.raw(Method::POST, "/files", Some(("image/png", data)));
    let name = |body: (StatusCode, Vec<u8>)| {
        serde_json::from_slice::<Value>(&body.1).unwrap()["name"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let shown = name(upload(PNG.to_vec()).await);
    let hidden = name(upload([PNG, b"x"].concat()).await);
    admin
        .write("", &open, &format!("![](/files/{shown}) [[Секрет]]"))
        .await;
    admin.write("", &secret, &format!("![](/files/{hidden})")).await;

    let share = async |body| {
        admin.post("/shares", body).await.1["token"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let view = share(json!({ "project": "main", "page": open })).await;
    let edit = share(json!({ "project": "main", "page": open, "edit": true })).await;
    let guest = Browser::new(&server);
    let base = format!("/shared/{view}");
    let status = async |path: String| guest.get(&format!("{base}{path}")).await.0;
    assert_eq!(
        guest
            .get(&format!("{base}/pages"))
            .await
            .1
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        guest.get(&format!("{base}/pages/{open}")).await.1["links"],
        json!([])
    );
    assert_eq!(status(format!("/files/{shown}")).await, StatusCode::OK);
    assert_eq!(status(format!("/files/{hidden}")).await, StatusCode::NOT_FOUND);
    assert_eq!(status(format!("/pages/{secret}")).await, StatusCode::NOT_FOUND);
    assert_eq!(
        status(format!("/pages/{secret}/doc")).await,
        StatusCode::NOT_FOUND
    );
    assert_eq!(status("/search?q=секрет".into()).await, StatusCode::FORBIDDEN);
    assert_eq!(guest.get("/shared/nope/pages").await.0, StatusCode::NOT_FOUND);

    assert_eq!(guest.write(&base, &open, "взлом").await, StatusCode::FORBIDDEN);
    let base = format!("/shared/{edit}");
    assert_eq!(
        guest.write(&base, &open, "правка гостя").await,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        guest
            .call(Method::DELETE, &format!("{base}/pages/{open}"), None)
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    let rename = guest
        .call(
            Method::PATCH,
            &format!("{base}/pages/{open}"),
            Some(json!({ "title": "x" })),
        )
        .await;
    assert_eq!(rename.0, StatusCode::FORBIDDEN);

    admin.call(Method::DELETE, &format!("/shares/{edit}"), None).await;
    assert_eq!(guest.get(&format!("{base}/pages")).await.0, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn foreign_sites_and_bad_files_are_refused() {
    let server = start(&[]).await;
    let admin = admin(&server).await;
    let jar = format!("recall={}", admin.cookies["recall"]);
    for origin in [Some("https://evil.com"), None] {
        let mut request = admin
            .http
            .post(format!("{}/v1/projects/main/pages", server.origin))
            .header("cookie", &jar);
        if let Some(origin) = origin {
            request = request.header("origin", origin);
        }
        let status = request
            .header("content-type", "application/json")
            .body("{\"title\":\"x\"}")
            .send()
            .await;
        assert_eq!(status.unwrap().status(), StatusCode::FORBIDDEN);
    }
    let svg = ("image/png", b"<svg onload=alert(1)>".to_vec());
    assert_eq!(
        admin.raw(Method::POST, "/files", Some(svg)).await.0,
        StatusCode::UNSUPPORTED_MEDIA_TYPE
    );
    assert_eq!(
        admin.get("/files/..%2f..%2fsys.png").await.0,
        StatusCode::NOT_FOUND
    );

    let mut forged = Browser::new(&server);
    let (data, _) = admin.cookies["recall"].split_once('.').unwrap();
    forged.cookies.insert("recall".into(), format!("{data}.AAAA"));
    assert_eq!(forged.get("/me").await.0, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn alone_mode_ignores_foreign_names() {
    let server = start(&[("RECALL_AUTH", "none")]).await;
    let browser = Browser::new(&server);
    assert_eq!(browser.get("/me").await.1["accounts"], false);
    let url = format!("{}/v1/me", server.origin);
    let rebound = browser
        .http
        .get(url)
        .header("host", "evil.com")
        .send()
        .await
        .unwrap();
    assert_eq!(rebound.status(), StatusCode::MISDIRECTED_REQUEST);
}

#[tokio::test]
async fn projects_are_separate() {
    let server = start(&[]).await;
    let admin = admin(&server).await;
    let editor = member(&server, &admin, "ed@example.com", "editor").await;
    let new = json!({ "name": "Mobile app" });
    assert_eq!(
        editor.post("/projects", new.clone()).await.0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(admin.post("/projects", new.clone()).await.1["id"], "mobile-app");
    assert_eq!(admin.post("/projects", new).await.0, StatusCode::CONFLICT);
    assert_eq!(editor.get("/projects").await.1.as_array().unwrap().len(), 2);

    let (_, page) = editor
        .post("/projects/mobile-app/pages", json!({ "title": "Release" }))
        .await;
    let id = page["id"].as_str().unwrap();
    assert_eq!(editor.get("/pages").await.1, json!([]));
    assert_eq!(editor.get(&format!("/pages/{id}")).await.0, StatusCode::NOT_FOUND);
    assert_eq!(editor.get("/projects/nope/pages").await.0, StatusCode::NOT_FOUND);

    let share = json!({ "project": "mobile-app", "page": id });
    let token = editor.post("/shares", share).await.1["token"]
        .as_str()
        .unwrap()
        .to_owned();
    let guest = Browser::new(&server);
    assert_eq!(
        guest.get(&format!("/shared/{token}/pages")).await.1[0]["title"],
        "Release"
    );
    assert_eq!(guest.get("/projects").await.0, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn pages_are_imported_once() {
    let server = start(&[]).await;
    let admin = admin(&server).await;
    let viewer = member(&server, &admin, "vi@example.com", "viewer").await;
    let notes = json!([
        { "title": "Note", "folder": "In/Deep", "text": "About ducks" },
        { "title": "note", "text": "The same title" },
    ]);
    assert_eq!(
        viewer.post("/import", notes.clone()).await.0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        admin.post("/import", notes.clone()).await,
        (StatusCode::OK, json!(["note"]))
    );
    assert_eq!(admin.post("/import", notes).await.1, json!(["Note", "note"]));
    assert_eq!(admin.get("/folders").await.1, json!(["In", "In/Deep"]));
    assert_eq!(admin.get("/search?q=ducks").await.1[0]["title"], "Note");
    let bad = admin
        .post("/import", json!([{ "title": "a|b", "text": "" }]))
        .await;
    assert_eq!(bad.0, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn projects_travel_in_archives() {
    let server = start(&[]).await;
    let admin = admin(&server).await;
    let editor = member(&server, &admin, "ed@example.com", "editor").await;
    let viewer = member(&server, &admin, "vi@example.com", "viewer").await;

    let picture = include_bytes!("../../pdf/tests/picture.png").to_vec();
    let sent = Some(("image/png", picture.clone()));
    let (_, answer) = admin.raw(Method::POST, "/files", sent).await;
    let file = serde_json::from_slice::<Value>(&answer).unwrap()["name"]
        .as_str()
        .unwrap()
        .to_owned();
    let new = json!({ "title": "План/1", "folder": "Work/Deep" });
    let id = admin.post("/pages", new).await.1["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let text = format!("![a](/files/{file})\n\nuses:: [[Nowhere]]");
    let saved = admin.write("/projects/main", &id, &text).await;
    assert_eq!(saved, StatusCode::NO_CONTENT);
    admin.post("/folders", json!({ "path": "Empty" })).await;

    let links = admin.get("/links").await.1;
    assert_eq!(
        links,
        json!([{ "from": id, "to": null, "title": "Nowhere", "relation": "uses" }])
    );

    let (status, pdf) = viewer.raw(Method::GET, &format!("/pages/{id}/pdf"), None).await;
    assert!(status == StatusCode::OK && pdf.starts_with(b"%PDF-"));
    let share = json!({ "project": "main", "page": id });
    let token = admin.post("/shares", share).await.1["token"]
        .as_str()
        .unwrap()
        .to_owned();
    let guest = Browser::new(&server);
    let shared = format!("/shared/{token}");
    let path = format!("{shared}/pages/{id}/pdf");
    assert_eq!(guest.raw(Method::GET, &path, None).await.0, StatusCode::OK);
    for path in ["/links", "/export?format=recall"] {
        let path = format!("{shared}{path}");
        assert_eq!(guest.get(&path).await.0, StatusCode::FORBIDDEN);
    }
    assert_eq!(viewer.get("/export?format=recall").await.0, StatusCode::FORBIDDEN);

    let (_, notes) = editor.raw(Method::GET, "/export?format=markdown", None).await;
    let mut notes = zip::ZipArchive::new(std::io::Cursor::new(notes)).unwrap();
    let mut names: Vec<_> = notes
        .file_names()
        .map(|name| name.unwrap().into_owned())
        .collect();
    names.sort();
    let page = "Work/Deep/План-1.md".to_owned();
    let wanted = ["Empty/", "Work/", "Work/Deep/", &page, &format!("files/{file}")];
    assert_eq!(names, wanted);
    let text = std::io::read_to_string(notes.by_name(&page).unwrap()).unwrap();
    assert!(text.starts_with(&format!("![a](../../files/{file})")));

    let (_, whole) = editor.raw(Method::GET, "/export?format=recall", None).await;
    assert_eq!(&whole[30..41], b"recall.json");
    let send = async |who: &Browser, data: Vec<u8>| {
        let body = Some(("application/zip", data));
        let (status, answer) = who.raw(Method::POST, "/import-project", body).await;
        (
            status,
            serde_json::from_slice::<Value>(&answer).unwrap_or_default(),
        )
    };
    assert_eq!(send(&editor, whole.clone()).await.0, StatusCode::FORBIDDEN);
    let mut damaged = whole.clone();
    let at = whole.windows(8).position(|w| w == &picture[..8]).unwrap();
    damaged[at + 50] ^= 1;
    for bad in [damaged, whole[..whole.len() / 2].to_vec(), b"PK".to_vec()] {
        assert_eq!(send(&admin, bad).await.0, StatusCode::UNPROCESSABLE_ENTITY);
    }
    assert_eq!(admin.get("/projects").await.1.as_array().unwrap().len(), 1);

    let (status, copy) = send(&admin, whole).await;
    assert_eq!((status, &copy["name"]), (StatusCode::OK, &json!("main 2")));
    let base = format!("/projects/{}", copy["id"].as_str().unwrap());
    let pages = admin.get(&format!("{base}/pages")).await.1;
    assert_eq!(
        pages,
        json!([{ "id": id, "title": "План/1", "folder": "Work/Deep" }])
    );
    let folders = admin.get(&format!("{base}/folders")).await.1;
    assert_eq!(folders, json!(["Empty", "Work", "Work/Deep"]));
    let same = admin
        .raw(Method::GET, &format!("{base}/files/{file}"), None)
        .await;
    assert_eq!(same, (StatusCode::OK, picture));
    let saved = admin.write(&base, &id, "still editable").await;
    assert_eq!(saved, StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn folders_hold_pages() {
    let server = start(&[]).await;
    let admin = admin(&server).await;
    let viewer = member(&server, &admin, "vi@example.com", "viewer").await;
    let folder = |path: &str| json!({ "path": path });
    let list = async || admin.get("/folders").await.1;
    assert_eq!(admin.post("/folders", folder("Work / Plans")).await.0, 204);
    assert_eq!(list().await, json!(["Work", "Work/Plans"]));
    assert_eq!(
        admin.post("/folders", folder("Work")).await.0,
        StatusCode::CONFLICT
    );
    let bad = admin.post("/folders", folder("a/..")).await;
    assert_eq!(bad.0, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        viewer.post("/folders", folder("x")).await.0,
        StatusCode::FORBIDDEN
    );

    let new = json!({ "title": "May", "folder": "Work/Plans" });
    let (_, page) = admin.post("/pages", new).await;
    assert_eq!(page["folder"], "Work/Plans");
    let (_, top) = admin.post("/pages", json!({ "title": "Top" })).await;
    let path = format!("/pages/{}", top["id"].as_str().unwrap());
    let into = Some(json!({ "folder": "Work" }));
    assert_eq!(admin.call(Method::PATCH, &path, into).await.0, 204);

    let rename = async |from: &str, to: &str| {
        let body = Some(json!({ "from": from, "to": to }));
        admin.call(Method::PATCH, "/folders", body).await.0
    };
    assert_eq!(
        rename("Work", "Work/Inside").await,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(rename("Nope", "X").await, StatusCode::NOT_FOUND);
    assert_eq!(rename("Work", "Job").await, 204);
    assert_eq!(list().await, json!(["Job", "Job/Plans"]));
    let places = async || {
        let (_, pages) = admin.get("/pages").await;
        let pages = pages.as_array().unwrap().clone();
        pages
            .iter()
            .map(|p| p["folder"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(places().await, ["Job/Plans", "Job"]);

    // Deleting a folder never deletes pages.
    let gone = admin.call(Method::DELETE, "/folders?path=Job", None).await;
    assert_eq!(gone.0, 204);
    assert_eq!(list().await, json!(["Plans"]));
    assert_eq!(places().await, ["Plans", ""]);
    let (_, journal) = admin.get("/journal").await;
    assert_eq!(journal["records"][0]["action"], "folder_deleted");

    // A guest with a link to one page does not learn the folder.
    let share = json!({ "project": "main", "page": page["id"] });
    let token = admin.post("/shares", share).await.1["token"]
        .as_str()
        .unwrap()
        .to_owned();
    let guest = Browser::new(&server);
    let (_, pages) = guest.get(&format!("/shared/{token}/pages")).await;
    assert_eq!(pages[0]["folder"], "");
    assert_eq!(guest.get(&format!("/shared/{token}/folders")).await.1, json!([]));
}

#[tokio::test]
async fn preferences_are_kept_for_each_person() {
    let extra = [("RECALL_TERMS_URL", "https://example.com/terms")];
    let server = start(&extra).await;
    let admin = admin(&server).await;
    let other = member(&server, &admin, "ed@example.com", "viewer").await;
    let put = async |who: &Browser, body: Value| who.call(Method::PUT, "/settings", Some(body)).await.0;
    assert_eq!(admin.get("/me").await.1["settings"], Value::Null);
    assert_eq!(put(&admin, json!({ "theme": "ayu" })).await, 204);
    assert_eq!(put(&other, json!({ "theme": "nord" })).await, 204);
    assert_eq!(admin.get("/me").await.1["settings"]["theme"], "ayu");
    assert_eq!(put(&admin, json!({ "x": "y".repeat(20_000) })).await, 413);
    let guest = Browser::new(&server);
    assert_eq!(put(&guest, json!({})).await, StatusCode::UNAUTHORIZED);
    let (_, about) = guest.get("/about").await;
    assert_eq!(about["terms"], "https://example.com/terms");
    assert!(about["version"].is_string());
}

#[tokio::test]
async fn projects_can_be_closed_deleted_and_restored() {
    let server = start(&[]).await;
    let admin = admin(&server).await;
    let ann = member(&server, &admin, "ann@example.com", "editor").await;
    let bob = member(&server, &admin, "bob@example.com", "editor").await;
    let name = json!({ "name": "Secret" });
    admin.post("/projects", name.clone()).await;
    let plan = json!({ "title": "Plan" });
    let (_, page) = ann.post("/projects/secret/pages", plan).await;
    let share = json!({ "project": "secret", "page": page["id"] });
    let (_, share) = ann.post("/shares", share).await;
    let shared = format!("/shared/{}/pages", share["token"].as_str().unwrap());
    let one_share = format!("/shares/{}", share["token"].as_str().unwrap());

    let members = |ids: Value| Some(json!({ "members": ids }));
    let path = "/projects/secret/members";
    let ann_id = ann.get("/me").await.1["id"].clone();
    let only_ann = members(json!([ann_id, "nobody"]));
    let refused = bob.call(Method::PUT, path, only_ann.clone()).await;
    assert_eq!(refused.0, StatusCode::FORBIDDEN);
    admin.call(Method::PUT, path, only_ann).await;
    let (_, list) = admin.get("/projects").await;
    assert_eq!(list[1]["members"], json!([ann_id]));

    let count = async |who: &Browser| who.get("/projects").await.1.as_array().unwrap().len();
    assert_eq!(
        (count(&admin).await, count(&ann).await, count(&bob).await),
        (2, 2, 1)
    );
    assert!(ann.get("/projects").await.1[1].get("members").is_none());
    assert_eq!(ann.get("/projects/secret/pages").await.0, StatusCode::OK);
    // Nothing tells that the project exists: not its pages, links or records.
    assert_eq!(bob.get("/projects/secret/pages").await.0, StatusCode::NOT_FOUND);
    let links = format!("/shares?project=secret&page={}", page["id"].as_str().unwrap());
    assert_eq!(ann.get(&links).await.1.as_array().unwrap().len(), 1);
    assert_eq!(bob.get(&links).await.0, StatusCode::NOT_FOUND);
    let new = json!({ "project": "secret", "page": page["id"] });
    assert_eq!(bob.post("/shares", new).await.0, StatusCode::NOT_FOUND);
    let removed = bob.call(Method::DELETE, &one_share, None).await;
    assert_eq!(removed.0, StatusCode::NOT_FOUND);
    assert_eq!(bob.get("/journal").await.1["records"], json!([]));
    assert_ne!(ann.get("/journal").await.1["records"], json!([]));

    let guest = Browser::new(&server);
    assert_eq!(guest.get(&shared).await.0, StatusCode::OK);
    let delete = async |who: &Browser, id: &str| {
        let path = format!("/projects/{id}");
        who.call(Method::DELETE, &path, None).await.0
    };
    assert_eq!(delete(&ann, "secret").await, StatusCode::FORBIDDEN);
    assert_eq!(delete(&admin, "main").await, StatusCode::CONFLICT);
    assert_eq!(delete(&admin, "secret").await, StatusCode::NO_CONTENT);
    assert_eq!(guest.get(&shared).await.0, StatusCode::NOT_FOUND);
    let pages = admin.get("/projects/secret/pages").await;
    assert_eq!(pages.0, StatusCode::NOT_FOUND);
    assert_eq!(count(&admin).await, 1);
    assert_eq!(ann.get("/deleted-projects").await.0, StatusCode::FORBIDDEN);
    assert_eq!(admin.get("/deleted-projects").await.1[0]["name"], "Secret");

    let restore = async |who: &Browser| who.post("/deleted-projects/secret", json!({})).await.0;
    assert_eq!(restore(&ann).await, StatusCode::FORBIDDEN);
    assert_eq!(restore(&admin).await, StatusCode::NO_CONTENT);
    assert_eq!(restore(&admin).await, StatusCode::NOT_FOUND);
    assert_eq!(guest.get(&shared).await.1[0]["title"], "Plan");
    assert_eq!((count(&ann).await, count(&bob).await), (2, 1));
}

#[tokio::test]
async fn the_journal_tells_who_did_what() {
    let server = start(&[]).await;
    let admin = admin(&server).await;
    let editor = member(&server, &admin, "ed@example.com", "editor").await;
    let viewer = member(&server, &admin, "vi@example.com", "viewer").await;
    let (_, page) = editor.post("/pages", json!({ "title": "Plan" })).await;
    let id = page["id"].as_str().unwrap();
    editor.write("", id, "one").await;
    editor.write("", id, "one two").await;
    let rename = Some(json!({ "title": "Plans" }));
    admin.call(Method::PATCH, &format!("/pages/{id}"), rename).await;

    let actions = async |browser: &Browser| -> Vec<String> {
        let (_, journal) = browser.get("/journal").await;
        let records = journal["records"].as_array().unwrap().clone();
        records
            .iter()
            .map(|r| r["action"].as_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!(
        actions(&editor).await,
        ["page_renamed", "page_edited", "page_created"]
    );
    let all = actions(&admin).await;
    assert_eq!(all.iter().filter(|a| *a == "joined").count(), 3);
    assert_eq!(all.iter().filter(|a| *a == "invited").count(), 2);
    assert_eq!(viewer.get("/journal").await.0, StatusCode::FORBIDDEN);
    let (_, journal) = admin.get("/journal").await;
    assert_eq!(journal["records"][0]["subject"], "Plans");
    assert_eq!(journal["records"][0]["detail"], "Plan");
}

#[tokio::test]
async fn tags_are_renamed_by_editors() {
    let server = start(&[]).await;
    let admin = admin(&server).await;
    let viewer = member(&server, &admin, "vi@example.com", "viewer").await;
    let id = admin.post("/pages", json!({ "title": "Page" })).await.1["id"]
        .as_str()
        .unwrap()
        .to_owned();
    admin.write("/projects/main", &id, "#old and #old/in").await;
    let pages = viewer.get("/pages").await.1;
    assert_eq!(pages[0]["tags"], json!(["old", "old/in"]));
    let rename = async |who: &Browser, from: &str, to: &str| {
        let body = json!({ "from": from, "to": to });
        who.call(Method::PATCH, "/tags", Some(body)).await.0
    };
    assert_eq!(rename(&viewer, "old", "new").await, StatusCode::FORBIDDEN);
    assert_eq!(
        rename(&admin, "old", "a b").await,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(rename(&admin, "none", "new").await, StatusCode::NOT_FOUND);
    assert_eq!(rename(&admin, "old", "new").await, StatusCode::NO_CONTENT);
    assert_eq!(viewer.get("/pages").await.1[0]["tags"], json!(["new", "new/in"]));
    let record = &admin.get("/journal").await.1["records"][0];
    assert_eq!(
        (&record["action"], &record["subject"]),
        (&json!("tag_renamed"), &json!("#new"))
    );
}
