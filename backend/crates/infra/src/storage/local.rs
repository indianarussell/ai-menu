use std::path::PathBuf;

use application::{FileStorage, StorageError, UploadTarget};
use async_trait::async_trait;
use chrono::{DateTime, Utc};

/// A folder on this computer, served by the API itself. Development only.
pub struct LocalStorage {
    folder: PathBuf,
}

impl LocalStorage {
    pub fn new(folder: impl Into<PathBuf>) -> Self {
        Self { folder: folder.into() }
    }

    /// Only names this app makes: letters, digits, one hyphen and an extension.
    pub fn path(&self, name: &str) -> Option<PathBuf> {
        let safe = !name.starts_with('.')
            && name.len() <= 80
            && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.')
            && !name.contains("..");
        safe.then(|| self.folder.join(name))
    }
}

#[async_trait]
impl FileStorage for LocalStorage {
    fn upload_target(
        &self,
        name: &str,
        _content_type: &str,
        _now: DateTime<Utc>,
    ) -> Result<UploadTarget, StorageError> {
        let url = format!("/api/photos/{name}");
        Ok(UploadTarget { upload_url: url.clone(), public_url: url })
    }

    async fn put(
        &self,
        name: &str,
        _content_type: &str,
        bytes: Vec<u8>,
    ) -> Result<String, StorageError> {
        let path = self.path(name).ok_or_else(|| StorageError("bad file name".into()))?;
        let write = async {
            tokio::fs::create_dir_all(&self.folder).await?;
            tokio::fs::write(path, bytes).await
        };
        write.await.map_err(|e: std::io::Error| StorageError(e.to_string()))?;
        Ok(format!("/api/photos/{name}"))
    }
}
