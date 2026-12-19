//! HTTP server: the web interface, its API and sign-in.

mod api;
mod auth;
mod error;
mod guard;
pub mod settings;

use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use anyhow::{Context, Result};
use axum::{Router, middleware};
use base64::{Engine as _, prelude::BASE64_URL_SAFE_NO_PAD as BASE64};
use object_store::ObjectStore;
use recall_engine::Engine;
use recall_storage::{
    Project, Projects, System, Workspace,
    journal::{Entry, Journal},
};
use tokio::sync::OnceCell;
use tower_http::services::{ServeDir, ServeFile};

use auth::User;
use settings::{Auth, Settings};

/// How long a change of rights may take to apply on other instances.
const RIGHTS_CACHE: Duration = Duration::from_secs(30);

/// Addresses of the web application, the same as in `apps/web/src/lib/app.svelte.ts`.
const SCREENS: [&str; 8] = [
    "/about",
    "/legal",
    "/settings",
    "/projects",
    "/people",
    "/journal",
    "/w/{*rest}",
    "/s/{*rest}",
];

pub struct App {
    settings: Settings,
    store: Arc<dyn ObjectStore>,
    system: System,
    projects: Projects,
    journal: Journal,
    /// Recently checked projects, with who may open them.
    access: Mutex<HashMap<String, (Instant, Project)>>,
    /// Opened when first needed.
    engines: Mutex<HashMap<String, Arc<OnceCell<Engine>>>>,
    /// Where the search index of a project is kept.
    cache: Box<CachePath>,
    /// Signs cookies. Kept in the bucket, so all instances share it.
    key: Vec<u8>,
    users: Mutex<HashMap<String, (Instant, User)>>,
    /// A PDF takes a whole processor.
    printing: tokio::sync::Semaphore,
}

type Shared = Arc<App>;
type CachePath = dyn Fn(&str) -> Result<PathBuf> + Send + Sync;

impl App {
    /// `project` is the one that exists from the start.
    pub async fn new(
        settings: Settings,
        store: Arc<dyn ObjectStore>,
        project: &str,
        cache: impl Fn(&str) -> Result<PathBuf> + Send + Sync + 'static,
    ) -> Result<Shared> {
        let system = System::new(store.clone());
        system
            .create("config", "cookie-key", &random_token::<32>())
            .await?;
        let key: String = system
            .get("config", "cookie-key")
            .await?
            .context("no cookie key")?;
        Ok(Arc::new(Self {
            settings,
            projects: Projects::new(store.clone(), project),
            journal: Journal::new(store.clone()),
            access: Mutex::default(),
            engines: Mutex::default(),
            cache: Box::new(cache),
            store,
            system,
            key: BASE64.decode(key).context("the cookie key is damaged")?,
            users: Mutex::default(),
            printing: tokio::sync::Semaphore::new(2),
        }))
    }

    /// `None` if there is no such project.
    async fn project(&self, id: &str) -> Result<Option<Project>> {
        if let Some((at, project)) = self.lock_access().get(id)
            && at.elapsed() < RIGHTS_CACHE
        {
            return Ok(Some(project.clone()));
        }
        let project = self.projects.get(id).await?;
        // Unknown ids come from outside and would fill the memory.
        match &project {
            Some(found) => {
                let entry = (Instant::now(), found.clone());
                self.lock_access().insert(id.to_owned(), entry);
            }
            None => self.forget(id),
        }
        Ok(project)
    }

    /// Call after changing a project.
    fn forget(&self, project: &str) {
        self.lock_access().remove(project);
    }

    fn lock_access(&self) -> std::sync::MutexGuard<'_, HashMap<String, (Instant, Project)>> {
        self.access.lock().expect("no panics under this lock")
    }

    /// `None` if there is no such project.
    async fn engine(&self, project: &str) -> Result<Option<Arc<OnceCell<Engine>>>> {
        if self.project(project).await?.is_none() {
            return Ok(None);
        }
        let cell = self.lock_engines().entry(project.to_owned()).or_default().clone();
        cell.get_or_try_init(|| async {
            let ws = Workspace::new(self.store.clone(), project);
            let engine = Engine::open(ws, &(self.cache)(project)?).await?;
            anyhow::Ok(engine.with_max_age(Duration::from_secs(1)))
        })
        .await?;
        Ok(Some(cell))
    }

    fn lock_engines(&self) -> std::sync::MutexGuard<'_, HashMap<String, Arc<OnceCell<Engine>>>> {
        self.engines.lock().expect("no panics under this lock")
    }

    /// The change is already made, so a failure here only goes to the log.
    async fn record(&self, entry: Entry) {
        if let Err(e) = self.journal.add(entry).await {
            tracing::error!("the journal was not written: {e:#}");
        }
    }

    /// The link that makes the first administrator, while there is none.
    pub async fn setup_link(&self) -> Result<Option<String>> {
        if matches!(self.settings.auth, Auth::None) || auth::has_admin(self).await? {
            return Ok(None);
        }
        let code = auth::create_setup_invite(self).await?;
        Ok(Some(format!("{}/auth/login?invite={code}", self.settings.origin)))
    }

    /// Compacts old updates from time to time.
    pub async fn maintain(self: Arc<Self>) {
        loop {
            tokio::time::sleep(Duration::from_secs(30 * 60)).await;
            if let Err(e) = self.tidy().await {
                tracing::error!("maintenance failed: {e:#}");
            }
        }
    }

    async fn purge(&self) -> Result<()> {
        for id in self.projects.purge().await? {
            self.lock_engines().remove(&id);
            // The search index holds the text of the pages. Other instances keep theirs until
            // the cache directory is cleaned.
            let index = (self.cache)(&id)?;
            for suffix in ["", "-wal", "-shm"] {
                let mut path = index.clone().into_os_string();
                path.push(suffix);
                if let Err(e) = std::fs::remove_file(&path)
                    && e.kind() != std::io::ErrorKind::NotFound
                {
                    tracing::warn!("cannot remove the index of {id}: {e}");
                }
            }
            tracing::info!("the data of the deleted project {id} is removed");
        }
        Ok(())
    }

    async fn tidy(&self) -> Result<()> {
        self.journal.trim().await?;
        self.purge().await?;
        for project in self.projects.list().await? {
            if let Some(engine) = self.engine(&project.id).await? {
                let done = engine
                    .get()
                    .context("the project is not open")?
                    .maintain()
                    .await?;
                tracing::info!("{}: {done}", project.name);
            }
        }
        Ok(())
    }
}

pub fn router(app: Shared) -> Router {
    let web = &app.settings.web;
    let index = ServeFile::new(web.join("index.html")).precompressed_gzip();
    // The application shows its own screen at unknown addresses, but the status must be honest.
    let files = ServeDir::new(web)
        .precompressed_gzip()
        .not_found_service(index.clone());
    let mut screens = Router::new();
    for path in SCREENS {
        screens = screens.route_service(path, index.clone());
    }
    // Names of these files contain a hash of the content. A missing one must not turn into a page.
    let assets = Router::new()
        .fallback_service(ServeDir::new(web.join("assets")).precompressed_gzip())
        .layer(middleware::map_response(guard::cache_assets));
    Router::new()
        .nest("/auth", auth::routes())
        .nest("/v1", api::routes(&app))
        .nest("/assets", assets)
        .merge(screens)
        .fallback_service(files)
        .layer(middleware::from_fn_with_state(app.clone(), guard::protect))
        .with_state(app)
}

fn random_token<const N: usize>() -> String {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).expect("the system has no randomness");
    BASE64.encode(bytes)
}
