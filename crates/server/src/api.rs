//! The API of the web interface. The same content routes serve signed-in people
//! at `/v1/projects/{project}` and holders of a link at `/v1/shared/{token}`.

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use axum::{
    Extension, Json, Router,
    body::{Body, Bytes},
    extract::{DefaultBodyLimit, FromRequestParts, Path, Query, RawPathParams, Request, State},
    http::{StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{delete, get, patch, post, put},
};
use futures::StreamExt;
use recall_engine::{Edge, Engine, Listed, Page, archive};
use recall_storage::{
    Deleted, Project,
    journal::{Action, Entry, Record, Source, Who},
    now_ms,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::{io::AsyncWriteExt, sync::OnceCell};
use tokio_util::io::ReaderStream;

use crate::{
    App, Shared,
    auth::{Invite, User, hex, new_invite, require},
    error::{ApiError, FORBIDDEN, NOT_FOUND},
    random_token,
    settings::{Auth, Role},
};

const MAX_UPDATE: usize = 8 << 20;
/// Preferences of one person.
const MAX_SETTINGS: usize = 16 << 10;
const MAX_FILE: usize = 20 << 20;
const MAX_IMPORT: usize = 10 << 20;
const MAX_ARCHIVE: usize = 2 << 30;
/// Pages longer than a thick book, and pictures of one page all together.
const MAX_PDF_TEXT: usize = 2 << 20;
const MAX_PDF_FILES: usize = 200 << 20;
const TOO_LARGE: ApiError = ApiError(StatusCode::PAYLOAD_TOO_LARGE, "too_large");

type Answer<T> = Result<Json<T>, ApiError>;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Share {
    project: String,
    /// `None` shares every page.
    page: Option<String>,
    edit: bool,
    expires_ms: Option<u64>,
    created_by: String,
    created_ms: u64,
}

/// What the current request may do with pages.
#[derive(Clone)]
struct Access {
    who: Who,
    project: String,
    engine: Arc<OnceCell<Engine>>,
    /// Change the text.
    edit: bool,
    /// Create, rename and delete.
    manage: bool,
    /// Signed in, not a holder of a link.
    member: bool,
    /// The only visible page.
    only: Option<String>,
}

impl Access {
    fn engine(&self) -> Result<&Engine, ApiError> {
        self.engine.get().ok_or(NOT_FOUND)
    }

    async fn record(&self, app: &App, action: Action, id: &str, title: &str, detail: Option<String>) {
        let entry = Entry {
            who: self.who.clone(),
            action,
            project: Some(self.project.clone()),
            page: Some(id.into()),
            subject: title.into(),
            detail,
        };
        app.record(entry).await;
    }

    async fn page(&self, id: &str) -> Result<Page, ApiError> {
        if self.only.as_ref().is_some_and(|only| only != id) {
            return Err(NOT_FOUND);
        }
        self.engine()?.page(id).await?.ok_or(NOT_FOUND)
    }

    fn everything(&self) -> Result<(), ApiError> {
        if self.only.is_none() {
            Ok(())
        } else {
            Err(FORBIDDEN)
        }
    }

    fn check(&self, allowed: bool) -> Result<(), ApiError> {
        if allowed { Ok(()) } else { Err(FORBIDDEN) }
    }
}

pub fn routes(app: &Shared) -> Router<Shared> {
    let member = content().route_layer(middleware::from_fn_with_state(app.clone(), as_member));
    let guest = content().route_layer(middleware::from_fn_with_state(app.clone(), as_guest));
    Router::new()
        .route("/about", get(about))
        .route("/me", get(me))
        .route(
            "/settings",
            put(save_settings).layer(DefaultBodyLimit::max(MAX_SETTINGS)),
        )
        .route("/users", get(users))
        .route("/users/{id}", patch(change_user))
        .route("/invites", get(invites).post(invite))
        .route("/invites/{code}", delete(delete_invite))
        .route("/shares", get(shares).post(share))
        .route("/shares/{token}", delete(delete_share))
        .route("/journal", get(journal))
        .route("/projects", get(projects).post(create_project))
        .route(
            "/projects/{project}",
            patch(rename_project).delete(delete_project),
        )
        .route("/projects/{project}/members", put(set_members))
        .route("/import-project", post(import_project))
        .route("/deleted-projects", get(deleted_projects))
        .route("/deleted-projects/{project}", post(restore_project))
        .nest("/projects/{project}", member)
        .nest("/shared/{token}", guest)
}

fn content() -> Router<Shared> {
    Router::new()
        .route("/pages", get(pages).post(create))
        .route("/pages/{id}", get(page).patch(change).delete(remove))
        .route(
            "/folders",
            get(folders)
                .post(create_folder)
                .patch(move_folder)
                .delete(delete_folder),
        )
        .route("/pages/{id}/doc", get(document))
        .route(
            "/pages/{id}/updates",
            post(update).layer(DefaultBodyLimit::max(MAX_UPDATE)),
        )
        .route("/import", post(import).layer(DefaultBodyLimit::max(MAX_IMPORT)))
        .route("/pages/{id}/pdf", get(pdf))
        .route("/export", get(export))
        .route("/links", get(links))
        .route("/tags", patch(rename_tag))
        .route("/search", get(search))
        .route("/files", post(upload).layer(DefaultBodyLimit::max(MAX_FILE)))
        .route("/files/{name}", get(file))
}

fn param<'a>(params: &'a RawPathParams, name: &str) -> &'a str {
    params
        .iter()
        .find(|(n, _)| *n == name)
        .map_or("", |(_, value)| value)
}

fn user(user: &User) -> Who {
    Who {
        source: Source::User,
        name: user.name.clone(),
    }
}

/// The same answer for a closed project and for one that does not exist.
async fn enter(app: &App, user: &User, project: &str) -> Result<Arc<OnceCell<Engine>>, ApiError> {
    let found = app.project(project).await?.ok_or(NOT_FOUND)?;
    if !may_open(user, &found) {
        return Err(NOT_FOUND);
    }
    app.engine(project).await?.ok_or(NOT_FOUND)
}

fn may_open(user: &User, project: &Project) -> bool {
    let listed = |members: &Vec<String>| members.contains(&user.id);
    user.role == Role::Admin || project.members.as_ref().is_none_or(listed)
}

async fn as_member(
    State(app): State<Shared>,
    params: RawPathParams,
    request: Request,
    next: Next,
) -> Result<Response, ApiError> {
    let (mut parts, body) = request.into_parts();
    let member = User::from_request_parts(&mut parts, &app).await?;
    let project = param(&params, "project");
    let edit = member.role >= Role::Editor;
    parts.extensions.insert(Access {
        who: user(&member),
        engine: enter(&app, &member, project).await?,
        project: project.into(),
        edit,
        manage: edit,
        member: true,
        only: None,
    });
    Ok(next.run(Request::from_parts(parts, body)).await)
}

async fn as_guest(
    State(app): State<Shared>,
    params: RawPathParams,
    mut request: Request,
    next: Next,
) -> Result<Response, ApiError> {
    let token = param(&params, "token");
    let share: Share = app.system.get("shares", token).await?.ok_or(NOT_FOUND)?;
    if share.expires_ms.is_some_and(|at| at < now_ms()) {
        return Err(NOT_FOUND);
    }
    request.extensions_mut().insert(Access {
        who: Who {
            source: Source::Link,
            name: String::new(),
        },
        engine: app.engine(&share.project).await?.ok_or(NOT_FOUND)?,
        project: share.project,
        edit: share.edit,
        manage: false,
        member: false,
        only: share.page,
    });
    Ok(next.run(request).await)
}

async fn me(State(app): State<Shared>, user: User) -> Answer<Value> {
    let settings: Option<Value> = app.system.get("settings", &user.id).await?;
    Ok(Json(json!({
        "id": user.id, "name": user.name, "email": user.email, "role": user.role,
        "accounts": !matches!(app.settings.auth, Auth::None),
        "settings": settings,
    })))
}

/// The web interface decides what is inside, the server only keeps it.
async fn save_settings(
    State(app): State<Shared>,
    user: User,
    Json(settings): Json<serde_json::Map<String, Value>>,
) -> Result<StatusCode, ApiError> {
    app.system.put("settings", &user.id, &settings).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Where the code of an unchanged version is. Those who changed it set `RECALL_SOURCE_URL`.
const SOURCE: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/tree/v", env!("CARGO_PKG_VERSION"));

/// Open to everyone, like the page that shows it.
async fn about(State(app): State<Shared>) -> Json<Value> {
    let about = &app.settings.about;
    Json(json!({
        "version": env!("CARGO_PKG_VERSION"),
        "source": about.source.as_deref().unwrap_or(SOURCE), "privacy": about.privacy, "terms": about.terms,
    }))
}

// Pages

/// Page routes have one parameter for members and two for guests.
#[derive(Deserialize)]
struct Id {
    id: String,
}

async fn pages(Extension(access): Extension<Access>) -> Answer<Vec<Listed>> {
    if let Some(only) = &access.only {
        let page = access.page(only).await?;
        // Where it lies is not for guests.
        return Ok(Json(vec![Listed {
            id: page.id,
            title: page.title,
            folder: String::new(),
            tags: vec![],
        }]));
    }
    Ok(Json(access.engine()?.list().await?))
}

#[derive(Serialize)]
struct PageAnswer {
    id: String,
    title: String,
    /// Changes whenever the title or the text does.
    version: String,
    edit: bool,
    manage: bool,
    links: Vec<Value>,
}

async fn page(Extension(access): Extension<Access>, Path(Id { id }): Path<Id>) -> Answer<PageAnswer> {
    let page = access.page(&id).await?;
    let edges = if access.only.is_none() {
        access.engine()?.edges(&id).await?
    } else {
        vec![]
    };
    let link =
        |e: Edge| json!({ "outgoing": e.outgoing, "relation": e.relation, "title": e.title, "id": e.id });
    Ok(Json(PageAnswer {
        version: hex(&Sha256::digest(format!("{}\n{}", page.title, page.body)))[..16].to_owned(),
        id: page.id,
        title: page.title,
        edit: access.edit,
        manage: access.manage,
        links: edges.into_iter().map(link).collect(),
    }))
}

/// The document with its history, to edit and merge in the browser.
async fn document(
    Extension(access): Extension<Access>,
    Path(Id { id }): Path<Id>,
) -> Result<Response, ApiError> {
    access.page(&id).await?;
    let snapshot = access.engine()?.snapshot(&id).await?;
    let headers = [
        (header::CONTENT_TYPE, "application/octet-stream"),
        (header::CACHE_CONTROL, "no-store"),
    ];
    Ok((headers, snapshot).into_response())
}

async fn update(
    State(app): State<Shared>,
    Extension(access): Extension<Access>,
    Path(Id { id }): Path<Id>,
    update: Bytes,
) -> Result<StatusCode, ApiError> {
    access.check(access.edit)?;
    let page = access.page(&id).await?;
    match access.engine()?.apply(&id, update.to_vec()).await {
        Ok(()) => {
            access
                .record(&app, Action::PageEdited, &id, &page.title, None)
                .await;
            Ok(StatusCode::NO_CONTENT)
        }
        Err(e) => {
            tracing::warn!("update of {id} refused: {e:#}");
            Err(ApiError(StatusCode::CONFLICT, "update_refused"))
        }
    }
}

#[derive(Deserialize)]
struct NewPage {
    title: String,
    #[serde(default)]
    folder: String,
}

#[derive(Deserialize)]
struct PageChange {
    title: Option<String>,
    folder: Option<String>,
}

fn check_title(title: &str) -> Result<&str, ApiError> {
    let title = title.trim();
    // These would break [[links]] to the page.
    let bad =
        title.is_empty() || title.chars().count() > 200 || title.contains(['[', ']', '|', '#', '\n', '\r']);
    if bad {
        Err(ApiError(StatusCode::UNPROCESSABLE_ENTITY, "bad_title"))
    } else {
        Ok(title)
    }
}

fn check_folder(path: &str) -> Result<String, ApiError> {
    recall_engine::check_folder(path).map_err(|_| ApiError(StatusCode::UNPROCESSABLE_ENTITY, "bad_folder"))
}

async fn create(
    State(app): State<Shared>,
    Extension(access): Extension<Access>,
    Json(new): Json<NewPage>,
) -> Answer<Listed> {
    access.check(access.manage)?;
    let folder = check_folder(&new.folder)?;
    let page = access
        .engine()?
        .create_page(&folder, check_title(&new.title)?)
        .await?;
    access
        .record(&app, Action::PageCreated, &page.id, &page.title, None)
        .await;
    Ok(Json(page))
}

async fn change(
    State(app): State<Shared>,
    Extension(access): Extension<Access>,
    Path(Id { id }): Path<Id>,
    Json(new): Json<PageChange>,
) -> Result<StatusCode, ApiError> {
    access.check(access.manage)?;
    let page = access.page(&id).await?;
    let title = new.title.as_deref().map(check_title).transpose()?;
    let folder = new.folder.as_deref().map(check_folder).transpose()?;
    if let Some(title) = title.filter(|title| *title != page.title) {
        if !access.engine()?.rename(&id, title).await? {
            return Err(ApiError(StatusCode::CONFLICT, "title_taken"));
        }
        let old = Some(page.title.clone());
        access.record(&app, Action::PageRenamed, &id, title, old).await;
    }
    if let Some(folder) = folder.filter(|folder| *folder != page.folder) {
        access.engine()?.move_page(&id, &folder).await?;
        let title = title.unwrap_or(&page.title);
        access
            .record(&app, Action::PageMoved, &id, title, Some(folder))
            .await;
    }
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct Imported {
    title: String,
    #[serde(default)]
    folder: String,
    text: String,
}

/// Answers with the titles that were taken.
async fn import(
    State(app): State<Shared>,
    Extension(access): Extension<Access>,
    Json(pages): Json<Vec<Imported>>,
) -> Answer<Vec<String>> {
    access.check(access.manage)?;
    let pages = pages
        .into_iter()
        .map(|page| {
            Ok(recall_engine::NewPage {
                folder: check_folder(&page.folder)?,
                title: check_title(&page.title)?.to_owned(),
                text: page.text,
            })
        })
        .collect::<Result<Vec<_>, ApiError>>()?;
    let total = pages.len();
    let mut titles = HashSet::new();
    let (pages, repeated): (Vec<_>, Vec<_>) = pages
        .into_iter()
        .partition(|page| titles.insert(page.title.to_lowercase()));
    let mut skipped = access.engine()?.import(pages).await?;
    skipped.extend(repeated.into_iter().map(|page| page.title));
    if skipped.len() < total {
        let count = (total - skipped.len()).to_string();
        access
            .record_here(&app, Action::PagesImported, &count, None)
            .await;
    }
    Ok(Json(skipped))
}

// Folders

const BAD_FOLDER: ApiError = ApiError(StatusCode::UNPROCESSABLE_ENTITY, "bad_folder");

async fn folders(Extension(access): Extension<Access>) -> Answer<Vec<String>> {
    if access.only.is_some() {
        return Ok(Json(vec![]));
    }
    Ok(Json(access.engine()?.folders().await?))
}

#[derive(Deserialize)]
struct Folder {
    path: String,
}

impl Access {
    async fn existing_folder(&self, path: &str) -> Result<String, ApiError> {
        self.check(self.manage)?;
        let path = check_folder(path)?;
        if self.engine()?.folders().await?.contains(&path) {
            Ok(path)
        } else {
            Err(NOT_FOUND)
        }
    }

    async fn record_here(&self, app: &App, action: Action, path: &str, detail: Option<String>) {
        let entry = Entry {
            who: self.who.clone(),
            action,
            project: Some(self.project.clone()),
            page: None,
            subject: path.into(),
            detail,
        };
        app.record(entry).await;
    }
}

async fn create_folder(
    State(app): State<Shared>,
    Extension(access): Extension<Access>,
    Json(new): Json<Folder>,
) -> Result<StatusCode, ApiError> {
    access.check(access.manage)?;
    let path = check_folder(&new.path)?;
    if path.is_empty() {
        return Err(BAD_FOLDER);
    }
    if access.engine()?.folders().await?.contains(&path) {
        return Err(ApiError(StatusCode::CONFLICT, "folder_taken"));
    }
    access.engine()?.create_folder(&path).await?;
    access.record_here(&app, Action::FolderCreated, &path, None).await;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct FolderMove {
    from: String,
    to: String,
}

async fn move_folder(
    State(app): State<Shared>,
    Extension(access): Extension<Access>,
    Json(new): Json<FolderMove>,
) -> Result<StatusCode, ApiError> {
    let from = access.existing_folder(&new.from).await?;
    let to = check_folder(&new.to)?;
    if to.is_empty() || to.starts_with(&format!("{from}/")) {
        return Err(BAD_FOLDER);
    }
    if from == to {
        return Ok(StatusCode::NO_CONTENT);
    }
    if !access.engine()?.move_folder(&from, &to).await? {
        return Err(ApiError(StatusCode::CONFLICT, "folder_taken"));
    }
    access
        .record_here(&app, Action::FolderMoved, &to, Some(from))
        .await;
    Ok(StatusCode::NO_CONTENT)
}

async fn delete_folder(
    State(app): State<Shared>,
    Extension(access): Extension<Access>,
    Query(query): Query<Folder>,
) -> Result<StatusCode, ApiError> {
    let path = access.existing_folder(&query.path).await?;
    access.engine()?.delete_folder(&path).await?;
    access.record_here(&app, Action::FolderDeleted, &path, None).await;
    Ok(StatusCode::NO_CONTENT)
}

async fn remove(
    State(app): State<Shared>,
    Extension(access): Extension<Access>,
    Path(Id { id }): Path<Id>,
) -> Result<StatusCode, ApiError> {
    access.check(access.manage)?;
    let page = access.page(&id).await?;
    access.engine()?.delete(&id).await?;
    access
        .record(&app, Action::PageDeleted, &id, &page.title, None)
        .await;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct SearchQuery {
    q: String,
}

async fn search(Extension(access): Extension<Access>, Query(query): Query<SearchQuery>) -> Answer<Value> {
    access.everything()?;
    Ok(Json(json!(access.engine()?.find(&query.q, 12).await?)))
}

#[derive(Deserialize)]
struct TagChange {
    from: String,
    to: String,
}

async fn rename_tag(
    State(app): State<Shared>,
    Extension(access): Extension<Access>,
    Json(TagChange { from, to }): Json<TagChange>,
) -> Result<StatusCode, ApiError> {
    access.check(access.manage)?;
    let bad = ApiError(StatusCode::UNPROCESSABLE_ENTITY, "bad_tag");
    let (Some(from), Some(to)) = (recall_engine::check_tag(&from), recall_engine::check_tag(&to)) else {
        return Err(bad);
    };
    if access.engine()?.rename_tag(from, to).await? == 0 {
        return Err(NOT_FOUND);
    }
    let detail = Some(format!("#{from}"));
    access
        .record_here(&app, Action::TagRenamed, &format!("#{to}"), detail)
        .await;
    Ok(StatusCode::NO_CONTENT)
}

// Files

async fn upload(Extension(access): Extension<Access>, data: Bytes) -> Answer<Value> {
    access.check(access.edit)?;
    let kind =
        archive::image_type(&data).ok_or(ApiError(StatusCode::UNSUPPORTED_MEDIA_TYPE, "not_an_image"))?;
    let name = format!("{}.{kind}", hex(&Sha256::digest(&data)));
    access.engine()?.put_file(&name, data).await?;
    Ok(Json(json!({ "name": name })))
}

#[derive(Deserialize)]
struct Name {
    name: String,
}

async fn file(
    Extension(access): Extension<Access>,
    Path(Name { name }): Path<Name>,
) -> Result<Response, ApiError> {
    // A link to one page opens only the pictures on it.
    if let Some(only) = &access.only
        && !access.page(only).await?.body.contains(&name)
    {
        return Err(NOT_FOUND);
    }
    let kind = match name.rsplit_once('.').map(|(_, ext)| ext) {
        Some("png") => "image/png",
        Some("jpg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("avif") => "image/avif",
        _ => return Err(NOT_FOUND),
    };
    let data = access
        .engine()?
        .file(&name)
        .await
        .ok()
        .flatten()
        .ok_or(NOT_FOUND)?;
    // Private: a shared cache must not hand it to others after access is revoked.
    let headers = [
        (header::CONTENT_TYPE, kind),
        (header::CACHE_CONTROL, "private, max-age=31536000, immutable"),
    ];
    Ok((headers, data).into_response())
}

// Export and import

/// The browser saves such an answer as a file.
fn attachment(name: &str, kind: &'static str, body: Body) -> Response {
    let name = archive::file_name(name);
    let encoded: String = url::form_urlencoded::byte_serialize(name.as_bytes())
        .collect::<String>()
        .replace('+', "%20");
    let headers = [
        (header::CONTENT_TYPE, kind.to_owned()),
        (
            header::CONTENT_DISPOSITION,
            format!("attachment; filename*=UTF-8''{encoded}"),
        ),
        (header::CACHE_CONTROL, "no-store".into()),
    ];
    (headers, body).into_response()
}

async fn pdf(
    State(app): State<Shared>,
    Extension(access): Extension<Access>,
    Path(Id { id }): Path<Id>,
) -> Result<Response, ApiError> {
    let page = access.page(&id).await?;
    if page.body.len() > MAX_PDF_TEXT {
        return Err(TOO_LARGE);
    }
    let engine = access.engine()?;
    // Guests may not know what other pages there are, and cannot open them.
    let mut addresses = HashMap::new();
    if access.member {
        let root = format!("{}/w/{}/p", app.settings.origin, access.project);
        for other in engine.list().await? {
            addresses.insert(other.title.trim().to_lowercase(), format!("{root}/{}", other.id));
        }
    }
    let _turn = app.printing.acquire().await.map_err(anyhow::Error::from)?;
    let (mut files, mut size) = (HashMap::new(), 0);
    for name in archive::pictures(&page.body) {
        if let Some(data) = engine.file(&name).await? {
            size += data.len();
            if size > MAX_PDF_FILES {
                break;
            }
            files.insert(format!("/files/{name}"), data);
        }
    }
    let name = format!("{}.pdf", page.title);
    let made = tokio::task::spawn_blocking(move || {
        recall_pdf::render(&recall_pdf::Page {
            title: &page.title,
            text: &page.body,
            picture: &|address| files.get(address).cloned(),
            address: &|title| addresses.get(&title.trim().to_lowercase()).cloned(),
        })
    });
    let made = made.await.map_err(anyhow::Error::from)??;
    Ok(attachment(&name, "application/pdf", made.into()))
}

#[derive(Deserialize)]
struct Export {
    format: archive::Format,
}

async fn export(
    State(app): State<Shared>,
    Extension(access): Extension<Access>,
    Query(query): Query<Export>,
) -> Result<Response, ApiError> {
    access.check(access.manage)?;
    access.everything()?;
    let project = app.project(&access.project).await?.ok_or(NOT_FOUND)?;
    let file = tempfile::tempfile().map_err(anyhow::Error::from)?;
    let out = std::io::BufWriter::new(file.try_clone().map_err(anyhow::Error::from)?);
    access.engine()?.export(&project.name, query.format, out).await?;
    let detail = match query.format {
        archive::Format::Recall => "recall",
        archive::Format::Markdown => "markdown",
    };
    let file = rewound(file)?;
    access
        .record_here(&app, Action::ProjectExported, &project.name, None)
        .await;
    let body = Body::from_stream(ReaderStream::new(tokio::fs::File::from_std(file)));
    let name = format!("{} ({detail}).zip", project.name);
    Ok(attachment(&name, "application/zip", body))
}

fn rewound(mut file: std::fs::File) -> anyhow::Result<std::fs::File> {
    std::io::Seek::rewind(&mut file)?;
    Ok(file)
}

#[derive(Deserialize)]
struct ImportQuery {
    /// Otherwise the name is taken from the archive.
    name: Option<String>,
}

/// Always makes a new project, so nothing that exists can be spoiled.
async fn import_project(
    State(app): State<Shared>,
    by: User,
    Query(query): Query<ImportQuery>,
    body: Body,
) -> Answer<Project> {
    require(&by, Role::Admin)?;
    const BAD: ApiError = ApiError(StatusCode::UNPROCESSABLE_ENTITY, "bad_archive");
    let file = tempfile::tempfile().map_err(anyhow::Error::from)?;
    let mut out = tokio::fs::File::from_std(file.try_clone().map_err(anyhow::Error::from)?);
    let (mut body, mut size) = (body.into_data_stream(), 0);
    while let Some(part) = body.next().await {
        let part = part.map_err(|_| BAD)?;
        size += part.len();
        if size > MAX_ARCHIVE {
            return Err(TOO_LARGE);
        }
        out.write_all(&part).await.map_err(anyhow::Error::from)?;
    }
    out.flush().await.map_err(anyhow::Error::from)?;

    let copy = rewound(file.try_clone().map_err(anyhow::Error::from)?)?;
    let checked = tokio::task::spawn_blocking(move || archive::inspect(copy)).await;
    let manifest = checked.map_err(anyhow::Error::from)?.map_err(|e| {
        tracing::info!("an archive was refused: {e:#}");
        BAD
    })?;
    let wanted = ProjectName {
        name: query.name.unwrap_or(manifest.name),
    };
    let wanted = wanted.get()?;
    let mut project = app.projects.create(wanted).await?;
    for n in 2.. {
        if project.is_some() {
            break;
        }
        let short: String = wanted.chars().take(54).collect();
        project = app.projects.create(&format!("{short} {n}")).await?;
    }
    let project = project.expect("some number is always free");
    let filled = async {
        let engine = app.engine(&project.id).await?.ok_or(NOT_FOUND)?;
        let engine = engine.get().ok_or(NOT_FOUND)?;
        Ok::<_, ApiError>(engine.restore(rewound(file)?).await?)
    };
    if let Err(e) = filled.await {
        // Half of a project would look like a whole one.
        app.projects.delete(&project.id).await?;
        app.forget(&project.id);
        return Err(e);
    }
    let (action, id) = (Action::ProjectImported, Some(project.id.as_str()));
    record(&app, &by, action, id, &project.name, None).await;
    Ok(Json(project))
}

/// For the graph.
async fn links(Extension(access): Extension<Access>) -> Answer<Vec<recall_engine::Arrow>> {
    access.everything()?;
    Ok(Json(access.engine()?.all_links().await?))
}

// Projects

async fn projects(State(app): State<Shared>, user: User) -> Answer<Vec<Value>> {
    let all = app.projects.list().await?.into_iter();
    let open = all.filter(|project| may_open(&user, project)).map(|project| {
        let mut answer = json!({ "id": project.id, "name": project.name });
        if user.role == Role::Admin {
            answer["members"] = json!(project.members);
            answer["default"] = json!(project.id == app.projects.default_id());
        }
        answer
    });
    Ok(Json(open.collect()))
}

#[derive(Deserialize)]
struct ProjectName {
    name: String,
}

const BAD_NAME: ApiError = ApiError(StatusCode::UNPROCESSABLE_ENTITY, "bad_project");
const NAME_TAKEN: ApiError = ApiError(StatusCode::CONFLICT, "project_taken");

impl ProjectName {
    fn get(&self) -> Result<&str, ApiError> {
        let name = self.name.trim();
        let bad = name.is_empty() || name.chars().count() > 60 || name.contains(char::is_control);
        if bad { Err(BAD_NAME) } else { Ok(name) }
    }
}

async fn create_project(
    State(app): State<Shared>,
    by: User,
    Json(new): Json<ProjectName>,
) -> Answer<Project> {
    require(&by, Role::Admin)?;
    let project = app.projects.create(new.get()?).await?.ok_or(NAME_TAKEN)?;
    record(
        &app,
        &by,
        Action::ProjectCreated,
        Some(&project.id),
        &project.name,
        None,
    )
    .await;
    Ok(Json(project))
}

async fn rename_project(
    State(app): State<Shared>,
    by: User,
    Path(id): Path<String>,
    Json(new): Json<ProjectName>,
) -> Result<StatusCode, ApiError> {
    require(&by, Role::Admin)?;
    let name = new.get()?;
    let old = app.projects.get(&id).await?.ok_or(NOT_FOUND)?;
    if !app.projects.rename(&id, name).await? {
        return Err(NAME_TAKEN);
    }
    app.forget(&id);
    record(&app, &by, Action::ProjectRenamed, Some(&id), name, Some(old.name)).await;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct Members {
    /// `null` opens the project to everyone with an account.
    members: Option<Vec<String>>,
}

async fn set_members(
    State(app): State<Shared>,
    by: User,
    Path(id): Path<String>,
    Json(new): Json<Members>,
) -> Result<StatusCode, ApiError> {
    require(&by, Role::Admin)?;
    let project = app.projects.get(&id).await?.ok_or(NOT_FOUND)?;
    let known: Vec<(String, User)> = app.system.list("users").await?;
    let members = new.members.map(|mut ids| {
        ids.retain(|id| known.iter().any(|(_, user)| user.id == *id));
        ids.sort();
        ids.dedup();
        ids
    });
    let detail = if members.is_some() { "chosen" } else { "everyone" };
    app.projects.set_members(&id, members).await?;
    app.forget(&id);
    record(
        &app,
        &by,
        Action::AccessChanged,
        Some(&id),
        &project.name,
        Some(detail.into()),
    )
    .await;
    Ok(StatusCode::NO_CONTENT)
}

async fn delete_project(
    State(app): State<Shared>,
    by: User,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    require(&by, Role::Admin)?;
    let project = app.projects.get(&id).await?.ok_or(NOT_FOUND)?;
    if id == app.projects.default_id() {
        return Err(ApiError(StatusCode::CONFLICT, "default_project"));
    }
    app.projects.delete(&id).await?;
    app.forget(&id);
    record(&app, &by, Action::ProjectDeleted, Some(&id), &project.name, None).await;
    Ok(StatusCode::NO_CONTENT)
}

async fn deleted_projects(State(app): State<Shared>, by: User) -> Answer<Vec<Deleted>> {
    require(&by, Role::Admin)?;
    Ok(Json(app.projects.deleted().await?))
}

async fn restore_project(
    State(app): State<Shared>,
    by: User,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    require(&by, Role::Admin)?;
    let deleted = app.projects.deleted().await?;
    let project = deleted.into_iter().find(|p| p.id == id).ok_or(NOT_FOUND)?;
    if !app.projects.restore(&id).await? {
        return Err(NAME_TAKEN);
    }
    record(&app, &by, Action::ProjectRestored, Some(&id), &project.name, None).await;
    Ok(StatusCode::NO_CONTENT)
}

// Journal

async fn record(
    app: &App,
    by: &User,
    action: Action,
    project: Option<&str>,
    subject: &str,
    detail: Option<String>,
) {
    let entry = Entry {
        who: user(by),
        action,
        project: project.map(Into::into),
        page: None,
        subject: subject.into(),
        detail,
    };
    app.record(entry).await;
}

#[derive(Deserialize)]
struct JournalQuery {
    before: Option<String>,
}

const JOURNAL_PAGE: usize = 50;

async fn journal(State(app): State<Shared>, by: User, Query(query): Query<JournalQuery>) -> Answer<Value> {
    require(&by, Role::Editor)?;
    let mut records = app.journal.list(query.before.as_deref(), JOURNAL_PAGE).await?;
    let next = records
        .last()
        .filter(|_| records.len() == JOURNAL_PAGE)
        .map(|r| r.id.clone());
    if by.role < Role::Admin {
        let projects = app.projects.list().await?;
        let visible = |id: &String| projects.iter().any(|p| p.id == *id && may_open(&by, p));
        records.retain(|Record { entry, .. }| {
            !entry.action.is_private() && entry.project.as_ref().is_none_or(visible)
        });
    }
    Ok(Json(json!({ "records": records, "next": next })))
}

// People

async fn users(State(app): State<Shared>, user: User) -> Answer<Vec<User>> {
    require(&user, Role::Admin)?;
    let users = app.system.list("users").await?;
    Ok(Json(users.into_iter().map(|(_, user)| user).collect()))
}

#[derive(Deserialize)]
struct UserChange {
    role: Option<Role>,
    disabled: Option<bool>,
}

async fn change_user(
    State(app): State<Shared>,
    user: User,
    Path(id): Path<String>,
    Json(change): Json<UserChange>,
) -> Answer<User> {
    require(&user, Role::Admin)?;
    // This way at least one administrator always remains.
    if user.id == id {
        return Err(ApiError(StatusCode::CONFLICT, "own_account"));
    }
    let mut other: User = app.system.get("users", &id).await?.ok_or(NOT_FOUND)?;
    other.role = change.role.unwrap_or(other.role);
    other.disabled = change.disabled.unwrap_or(other.disabled);
    app.save_user(&other).await?;
    if let Some(role) = change.role {
        record(
            &app,
            &user,
            Action::RoleChanged,
            None,
            &other.name,
            Some(role.name().into()),
        )
        .await;
    }
    if let Some(disabled) = change.disabled {
        let action = if disabled {
            Action::Blocked
        } else {
            Action::Unblocked
        };
        record(&app, &user, action, None, &other.name, None).await;
    }
    Ok(Json(other))
}

async fn invites(State(app): State<Shared>, user: User) -> Answer<Vec<Value>> {
    require(&user, Role::Admin)?;
    let used: Vec<(String, String)> = app.system.list("invites-used").await?;
    let invites: Vec<(String, Invite)> = app.system.list("invites").await?;
    let open = invites
        .into_iter()
        .filter(|(code, invite)| {
            !invite.setup && invite.expires_ms > now_ms() && used.iter().all(|(c, _)| c != code)
        })
        .map(
            |(code, i)| json!({ "code": code, "role": i.role, "email": i.email, "expires_ms": i.expires_ms }),
        );
    Ok(Json(open.collect()))
}

#[derive(Deserialize)]
struct NewInvite {
    role: Role,
    email: Option<String>,
}

async fn invite(State(app): State<Shared>, user: User, Json(new): Json<NewInvite>) -> Answer<Value> {
    require(&user, Role::Admin)?;
    let invite = new_invite(&user, new.role, new.email)
        .map_err(|_| ApiError(StatusCode::UNPROCESSABLE_ENTITY, "bad_email"))?;
    let code = random_token::<16>();
    app.system.put("invites", &code, &invite).await?;
    let email = invite.email.as_deref().unwrap_or_default();
    record(
        &app,
        &user,
        Action::Invited,
        None,
        email,
        Some(invite.role.name().into()),
    )
    .await;
    Ok(Json(json!({ "code": code })))
}

async fn delete_invite(
    State(app): State<Shared>,
    user: User,
    Path(code): Path<String>,
) -> Result<StatusCode, ApiError> {
    require(&user, Role::Admin)?;
    app.system.delete("invites", &code).await?;
    record(&app, &user, Action::InviteRemoved, None, "", None).await;
    Ok(StatusCode::NO_CONTENT)
}

// Links

#[derive(Deserialize)]
struct ShareQuery {
    project: String,
    page: Option<String>,
}

async fn shares(
    State(app): State<Shared>,
    user: User,
    Query(query): Query<ShareQuery>,
) -> Answer<Vec<Value>> {
    require(&user, Role::Editor)?;
    enter(&app, &user, &query.project).await?;
    let shares: Vec<(String, Share)> = app.system.list("shares").await?;
    let active = shares
        .into_iter()
        .filter(|(_, s)| {
            s.project == query.project && s.page == query.page && s.expires_ms.is_none_or(|at| at > now_ms())
        })
        .map(|(token, s)| json!({ "token": token, "edit": s.edit, "expires_ms": s.expires_ms }));
    Ok(Json(active.collect()))
}

#[derive(Deserialize)]
struct NewShare {
    project: String,
    page: Option<String>,
    #[serde(default)]
    edit: bool,
    days: Option<u64>,
}

async fn share(State(app): State<Shared>, user: User, Json(new): Json<NewShare>) -> Answer<Value> {
    require(&user, Role::Editor)?;
    let engine = enter(&app, &user, &new.project).await?;
    let subject = match &new.page {
        Some(id) => {
            let engine = engine.get().ok_or(NOT_FOUND)?;
            engine.page(id).await?.ok_or(NOT_FOUND)?.title
        }
        // Opening everything to the outside is a decision for an administrator.
        None => {
            require(&user, Role::Admin)?;
            if new.edit {
                return Err(FORBIDDEN);
            }
            String::new()
        }
    };
    let share = Share {
        project: new.project,
        page: new.page,
        edit: new.edit,
        expires_ms: new.days.map(|days| now_ms() + days.min(3650) * 24 * 3600 * 1000),
        created_by: user.id.clone(),
        created_ms: now_ms(),
    };
    let token = random_token::<16>();
    app.system.put("shares", &token, &share).await?;
    let entry = Entry {
        who: self::user(&user),
        action: Action::LinkCreated,
        project: Some(share.project),
        page: share.page,
        subject,
        detail: share.edit.then(|| "edit".into()),
    };
    app.record(entry).await;
    Ok(Json(json!({ "token": token })))
}

async fn delete_share(
    State(app): State<Shared>,
    user: User,
    Path(token): Path<String>,
) -> Result<StatusCode, ApiError> {
    require(&user, Role::Editor)?;
    let share: Share = app.system.get("shares", &token).await?.ok_or(NOT_FOUND)?;
    enter(&app, &user, &share.project).await?;
    app.system.delete("shares", &token).await?;
    let entry = Entry {
        who: self::user(&user),
        action: Action::LinkRemoved,
        project: Some(share.project),
        page: share.page,
        subject: String::new(),
        detail: None,
    };
    app.record(entry).await;
    Ok(StatusCode::NO_CONTENT)
}
