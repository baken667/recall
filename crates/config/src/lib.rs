//! Where the knowledge base is. Secrets never go to the file, they come from the environment.

use std::{
    hash::{DefaultHasher, Hash, Hasher},
    path::{Path, PathBuf},
    sync::Arc,
};

use anyhow::{Context, Result, ensure};
use object_store::{ObjectStore, aws::AmazonS3Builder, local::LocalFileSystem};
use recall_engine::Engine;
use recall_storage::{Workspace, check_format};
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize, Hash)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// Separate knowledge bases can share one storage.
    pub project: String,
    pub storage: Storage,
}

#[derive(Debug, Serialize, Deserialize, Hash)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
pub enum Storage {
    Folder {
        path: PathBuf,
    },
    S3 {
        bucket: String,
        region: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        endpoint: Option<String>,
    },
}

pub fn default_path() -> Result<PathBuf> {
    Ok(dirs::home_dir()
        .context("no home directory")?
        .join(".config/recall/config.toml"))
}

impl Config {
    /// Settings of a server: from the environment, or from the file if it says nothing.
    pub fn from_env() -> Result<Self> {
        let var = |name| std::env::var(name).ok().filter(|value| !value.is_empty());
        let storage = match (var("RECALL_FOLDER"), var("RECALL_BUCKET")) {
            (Some(_), Some(_)) => anyhow::bail!("set either RECALL_FOLDER or RECALL_BUCKET"),
            (Some(path), None) => Storage::Folder {
                path: std::path::absolute(path)?,
            },
            (None, Some(bucket)) => Storage::S3 {
                bucket,
                region: var("RECALL_REGION").unwrap_or_else(|| "auto".into()),
                endpoint: var("RECALL_ENDPOINT"),
            },
            (None, None) => {
                return Self::load(&var("RECALL_CONFIG").map_or_else(default_path, |p| Ok(p.into()))?);
            }
        };
        Ok(Self {
            project: var("RECALL_PROJECT").unwrap_or_else(|| "main".into()),
            storage,
        })
    }

    pub fn load(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path)
            .with_context(|| format!("cannot read {}, run `recall init` first", path.display()))?;
        toml::from_str(&text).with_context(|| format!("mistake in {}", path.display()))
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        ensure!(
            !path.exists(),
            "{} already exists, remove it to start over",
            path.display()
        );
        std::fs::create_dir_all(path.parent().context("bad config path")?)?;
        std::fs::write(path, toml::to_string(self)?)?;
        Ok(())
    }

    pub fn store(&self) -> Result<Arc<dyn ObjectStore>> {
        let valid = |c: char| c.is_ascii_alphanumeric() || "-_".contains(c);
        ensure!(
            !self.project.is_empty() && self.project.chars().all(valid),
            "a project name consists of latin letters, digits, - and _"
        );
        Ok(match &self.storage {
            Storage::Folder { path } => {
                std::fs::create_dir_all(path).with_context(|| format!("cannot create {}", path.display()))?;
                Arc::new(LocalFileSystem::new_with_prefix(path)?)
            }
            Storage::S3 {
                bucket,
                region,
                endpoint,
            } => {
                for name in ["AWS_ACCESS_KEY_ID", "AWS_SECRET_ACCESS_KEY"] {
                    ensure!(
                        std::env::var_os(name).is_some(),
                        "set {name} to access the bucket"
                    );
                }
                let mut s3 = AmazonS3Builder::from_env()
                    .with_bucket_name(bucket)
                    .with_region(region);
                if let Some(endpoint) = endpoint {
                    s3 = s3
                        .with_endpoint(endpoint)
                        .with_allow_http(endpoint.starts_with("http://"));
                }
                Arc::new(s3.build()?)
            }
        })
    }

    /// A file for the search index of a project. It can be deleted at any time.
    pub fn cache(&self, project: &str) -> Result<PathBuf> {
        let dir = dirs::cache_dir().context("no cache directory")?.join("recall");
        std::fs::create_dir_all(&dir)?;
        #[cfg(unix)]
        {
            // The index contains the text of all pages.
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))?;
        }
        let mut hash = DefaultHasher::new();
        (project, &self.storage).hash(&mut hash);
        Ok(dir.join(format!("{:016x}.sqlite", hash.finish())))
    }

    pub async fn open(&self) -> Result<Engine> {
        let store = self.store()?;
        check_format(&*store).await?;
        Engine::open(Workspace::new(store, &self.project), &self.cache(&self.project)?).await
    }
}
