use std::path::{Path, PathBuf};

/// Filesystem layout:
/// `<root>/tenants/<tenant>/documents/<doc>/sources/<source>/original.<ext>`
#[derive(Clone, Debug)]
pub struct Storage {
    root: PathBuf,
}

impl Storage {
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub async fn ensure(&self) -> std::io::Result<()> {
        tokio::fs::create_dir_all(&self.root).await
    }

    pub fn document_dir(&self, tenant: &str, document: &str) -> PathBuf {
        self.root
            .join("tenants")
            .join(tenant)
            .join("documents")
            .join(document)
    }

    pub fn source_dir(&self, tenant: &str, document: &str, source: &str) -> PathBuf {
        self.document_dir(tenant, document)
            .join("sources")
            .join(source)
    }

    pub fn relative_source_path(
        tenant: &str,
        document: &str,
        source: &str,
        extension: &str,
    ) -> String {
        format!("tenants/{tenant}/documents/{document}/sources/{source}/original.{extension}")
    }

    pub fn resolve(&self, relative: &str) -> PathBuf {
        self.root.join(relative)
    }

    /// Write via a temporary file in the same directory, then rename, so a crash
    /// cannot leave a partially written original.
    pub async fn write_atomic(&self, relative: &str, bytes: &[u8]) -> std::io::Result<()> {
        let path = self.resolve(relative);
        if let Some(parent) = path.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }
        let temp = path.with_extension(format!("tmp-{}", uuid::Uuid::new_v4()));
        tokio::fs::write(&temp, bytes).await?;
        tokio::fs::rename(&temp, &path).await
    }

    pub async fn read(&self, relative: &str) -> std::io::Result<Vec<u8>> {
        tokio::fs::read(self.resolve(relative)).await
    }

    pub async fn remove_source_dir(&self, tenant: &str, document: &str, source: &str) {
        let _ = tokio::fs::remove_dir_all(self.source_dir(tenant, document, source)).await;
    }

    pub async fn remove_document_dir(&self, tenant: &str, document: &str) {
        let _ = tokio::fs::remove_dir_all(self.document_dir(tenant, document)).await;
    }

    pub async fn is_writable(&self) -> bool {
        let probe = self.root.join(".health-probe");
        match tokio::fs::write(&probe, b"ok").await {
            Ok(()) => {
                let _ = tokio::fs::remove_file(&probe).await;
                true
            }
            Err(_) => false,
        }
    }
}
