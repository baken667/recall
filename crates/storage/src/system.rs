//! Small JSON records outside of projects: users, invites, shared links.

use std::sync::Arc;

use anyhow::{Context, Result, ensure};
use futures::{StreamExt, TryStreamExt};
use object_store::{Error, ObjectStore, ObjectStoreExt, PutMode, PutOptions, path::Path};
use serde::{Serialize, de::DeserializeOwned};

#[derive(Clone)]
pub struct System {
    store: Arc<dyn ObjectStore>,
}

impl System {
    pub fn new(store: Arc<dyn ObjectStore>) -> Self {
        Self { store }
    }

    /// Keys come from requests, so they must not be able to leave their folder.
    fn path(kind: &str, key: &str) -> Result<Path> {
        let valid = |c: u8| c.is_ascii_alphanumeric() || c == b'-' || c == b'_';
        ensure!(
            !key.is_empty() && key.len() <= 128 && key.bytes().all(valid),
            "invalid key"
        );
        Ok(Path::from(format!("sys/{kind}/{key}")))
    }

    pub async fn get<T: DeserializeOwned>(&self, kind: &str, key: &str) -> Result<Option<T>> {
        let Ok(path) = Self::path(kind, key) else {
            return Ok(None);
        };
        match self.store.get(&path).await {
            Ok(found) => {
                let data = found.bytes().await?;
                Ok(Some(
                    serde_json::from_slice(&data).with_context(|| format!("{path} is damaged"))?,
                ))
            }
            Err(Error::NotFound { .. }) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    pub async fn put<T: Serialize>(&self, kind: &str, key: &str, value: &T) -> Result<()> {
        self.store
            .put(&Self::path(kind, key)?, serde_json::to_vec(value)?.into())
            .await?;
        Ok(())
    }

    /// False if the record already exists; it is left as it was.
    pub async fn create<T: Serialize>(&self, kind: &str, key: &str, value: &T) -> Result<bool> {
        let options = PutOptions::from(PutMode::Create);
        match self
            .store
            .put_opts(
                &Self::path(kind, key)?,
                serde_json::to_vec(value)?.into(),
                options,
            )
            .await
        {
            Ok(_) => Ok(true),
            Err(Error::AlreadyExists { .. } | Error::Precondition { .. }) => Ok(false),
            Err(e) => Err(e.into()),
        }
    }

    pub async fn delete(&self, kind: &str, key: &str) -> Result<()> {
        match self.store.delete(&Self::path(kind, key)?).await {
            Ok(()) | Err(Error::NotFound { .. }) => Ok(()),
            Err(e) => Err(e.into()),
        }
    }

    pub async fn list<T: DeserializeOwned>(&self, kind: &str) -> Result<Vec<(String, T)>> {
        let keys: Vec<String> = self
            .store
            .list(Some(&Path::from(format!("sys/{kind}"))))
            .map_ok(|object| object.location.filename().unwrap_or_default().to_owned())
            .try_collect()
            .await?;
        let mut found: Vec<_> = futures::stream::iter(keys)
            .map(|key| async move {
                Ok::<_, anyhow::Error>(self.get(kind, &key).await?.map(|value| (key, value)))
            })
            .buffer_unordered(16)
            .try_filter_map(|record| async { Ok(record) })
            .try_collect()
            .await?;
        found.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(found)
    }
}
