use facet::Facet;
mod sanitize_windows_path_component;

use directories_next::ProjectDirs;
use eyre::Context;
use eyre::bail;
pub use sanitize_windows_path_component::sanitize_windows_path_component;
use std::path::Path;
use std::path::PathBuf;
use std::sync::LazyLock;
use tokio::fs::create_dir_all;
use tokio::fs::try_exists;
use tracing::debug;
use tracing::field::debug;

static PROJECT_DIRS: LazyLock<ProjectDirs> = LazyLock::new(|| {
    let Some(project_dirs) = ProjectDirs::from_path(PathBuf::from("cloud_terrastodon")) else {
        panic!("Failed to acquire disk locations for project");
    };
    project_dirs
});
fn profile_path(name: &str, default: &Path) -> PathBuf {
    match std::env::var_os("CLOUD_TERRASTODON_PROFILE") {
        Some(path) => {
            let root = PathBuf::from(path);
            assert!(
                root.is_absolute(),
                "CLOUD_TERRASTODON_PROFILE must be absolute"
            );
            root.join(name)
        }
        None => default.to_owned(),
    }
}

#[test]
fn notebook_persistence_and_chat_are_outside_cleanup_targets() {
    let durable = [
        roaming_data_directory().join("favorites"),
        roaming_data_directory().join("notebooks"),
        local_notebook_directory(),
        roaming_data_directory().join("agent-chat"),
        AppDir::Config.join("agent-chat"),
    ];
    for dir in AppDir::ok_to_clean() {
        let target = dir.as_path_buf();
        for path in &durable {
            assert!(
                !path.starts_with(&target) && !target.starts_with(path),
                "Cleanup target {target:?} overlaps user data {path:?}"
            );
        }
    }
}
/// Persistent user content under the roaming profile.
pub fn roaming_data_directory() -> &'static Path {
    &DATA_DIR
}

/// Durable machine-local notebook data, independent of the execution cache.
pub fn local_notebook_directory() -> PathBuf {
    #[cfg(windows)]
    let root = PROJECT_DIRS
        .data_local_dir()
        .parent()
        .unwrap_or_else(|| PROJECT_DIRS.data_local_dir());
    #[cfg(not(windows))]
    let root = PROJECT_DIRS.data_local_dir();
    profile_path("local", root).join("notebooks")
}

static CACHE_DIR: LazyLock<PathBuf> =
    LazyLock::new(|| profile_path("cache", PROJECT_DIRS.cache_dir()));
static DATA_DIR: LazyLock<PathBuf> =
    LazyLock::new(|| profile_path("data", PROJECT_DIRS.data_dir()));
static CONFIG_DIR: LazyLock<PathBuf> =
    LazyLock::new(|| profile_path("config", PROJECT_DIRS.config_dir()));

#[derive(Debug, Clone, Facet)]
#[repr(u8)]
pub enum AppDir {
    Commands,
    Imports,
    Processed,
    Temp,
    Config,
    Tenants,
    WorkItems,
}
impl std::fmt::Display for AppDir {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            AppDir::Commands => "Commands",
            AppDir::Imports => "Imports",
            AppDir::Processed => "Processed",
            AppDir::Temp => "Temp",
            AppDir::Config => "Config",
            AppDir::Tenants => "Tenants",
            AppDir::WorkItems => "Work Items",
        })
    }
}
impl AppDir {
    pub fn as_path_buf(&self) -> PathBuf {
        match self {
            AppDir::Commands => CACHE_DIR.join("commands"),
            AppDir::WorkItems => CACHE_DIR.join("work_items"),
            AppDir::Imports => DATA_DIR.join("imports"),
            AppDir::Processed => DATA_DIR.join("processed"),
            AppDir::Temp => DATA_DIR.join("temp"),
            AppDir::Config => CONFIG_DIR.clone(),
            AppDir::Tenants => CONFIG_DIR.join("tenants"),
        }
    }
    pub fn join(self, path: impl AsRef<Path>) -> PathBuf {
        let buf: PathBuf = self.into();
        buf.join(path)
    }
    pub fn ok_to_clean() -> Vec<AppDir> {
        vec![
            Self::Commands,
            Self::Imports,
            Self::Processed,
            Self::Temp,
            Self::WorkItems,
        ]
    }
    pub fn variants() -> &'static [AppDir] {
        const VARIANTS: &[AppDir] = &[
            AppDir::Commands,
            AppDir::Imports,
            AppDir::Processed,
            AppDir::Temp,
            AppDir::Config,
            AppDir::Tenants,
            AppDir::WorkItems,
        ];
        VARIANTS
    }
}

#[async_trait::async_trait]
pub trait Existy {
    async fn ensure_dir_exists(&self) -> eyre::Result<()>;
    async fn ensure_parent_dir_exists(&self) -> eyre::Result<()>;
    async fn exists_async(&self) -> eyre::Result<bool>;
}
#[async_trait::async_trait]
impl<T: AsRef<Path>> Existy for T
where
    T: Sync,
{
    async fn ensure_dir_exists(&self) -> eyre::Result<()> {
        let path = self.as_ref();
        debug("Ensuring path exist: {path:?}");
        match try_exists(&path).await {
            Ok(true) => {
                if !path.is_dir() {
                    bail!("Path {} exists but isn't a dir!", path.display());
                }
                Ok(())
            }
            Ok(false) => {
                debug!("Creating {}", path.display());
                create_dir_all(&path)
                    .await
                    .wrap_err(format!("Ensuring dir exists: {}", path.display()))?;
                Ok(())
            }
            Err(e) => {
                bail!(
                    "Error encountered checking if {} exists: {:?}",
                    path.display(),
                    e
                );
            }
        }
    }
    async fn ensure_parent_dir_exists(&self) -> eyre::Result<()> {
        if let Some(parent) = self.as_ref().parent() {
            parent.ensure_dir_exists().await?;
            Ok(())
        } else {
            bail!("Could not acquire parent for {}", self.as_ref().display());
        }
    }
    async fn exists_async(&self) -> eyre::Result<bool> {
        tokio::fs::try_exists(&self).await.wrap_err(format!(
            "Checking if path exists: {:?}",
            self.as_ref() as &Path
        ))
    }
}
#[async_trait::async_trait]
impl Existy for AppDir {
    async fn ensure_dir_exists(&self) -> eyre::Result<()> {
        self.as_path_buf().ensure_dir_exists().await
    }
    async fn ensure_parent_dir_exists(&self) -> eyre::Result<()> {
        self.as_path_buf().ensure_parent_dir_exists().await
    }
    async fn exists_async(&self) -> eyre::Result<bool> {
        self.as_path_buf().exists_async().await
    }
}

impl From<AppDir> for PathBuf {
    fn from(dir: AppDir) -> Self {
        dir.as_path_buf()
    }
}
