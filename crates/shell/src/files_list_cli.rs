use crate::AgentApprovalStore;
use crate::FileListEntry;
use crate::file_list_target::FileListTarget;
use crate::file_path_normalization::absolute;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use facet::Shape;
use std::path::PathBuf;

/// List entries in an absolute directory path without modifying files.
#[derive(Debug, Clone, Facet)]
pub struct FilesListArgs {
    /// Absolute directory path to list.
    #[facet(figue::positional)]
    pub path: PathBuf,
    /// Optional file extension filter (for example, `mp4` or `.mp4`).
    #[facet(figue::named, default)]
    pub extension: Option<String>,
    /// Traverse subdirectories recursively (defaults to false).
    #[facet(figue::named, default)]
    pub recursive: bool,
}

impl FilesListArgs {
    pub(crate) fn validate(&self) -> Result<()> {
        if let Some(ext) = &self.extension {
            let trimmed = ext.trim().trim_start_matches('.');
            ensure!(
                !trimmed.is_empty(),
                "files list --extension cannot be empty"
            );
            ensure!(
                !trimmed.contains(['/', '\\', '\0']),
                "files list --extension cannot contain path separators or NUL"
            );
        }
        if self.path.as_os_str() == "$_" {
            return Ok(());
        }
        absolute(&self.path)
    }

    pub(crate) fn normalized_extension(&self) -> Option<&str> {
        self.extension
            .as_deref()
            .map(|ext| ext.trim().trim_start_matches('.'))
    }

    pub(crate) fn invoke(
        self,
        executor: &CloudTerrastodonExecutor,
        store: &AgentApprovalStore,
        target: FileListTarget,
    ) -> Result<CliOutput> {
        let entries = target.list(
            self.normalized_extension(),
            self.recursive,
            store.directory(),
            executor.cancellation(),
        )?;
        Ok(CliOutput::facet(entries))
    }

    pub(crate) fn static_source_shape(&self) -> &'static Shape {
        Vec::<FileListEntry>::SHAPE
    }
}

cloud_terrastodon_registry::register_thing!(FilesListArgs);
cloud_terrastodon_registry::register_agent_command!(FilesListArgs, effects = [Read]);
