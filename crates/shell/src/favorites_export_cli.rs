use crate::FavoriteFolderId;
use crate::FavoritesLibrary;
use crate::FavoritesReport;
use crate::FavoritesStore;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use std::path::PathBuf;

/// Preview or export both roots or a single folder. Files may contain sensitive names and account IDs.
#[derive(Debug, Clone, Facet)]
pub struct FavoritesExportArgs {
    /// New output file.
    #[facet(figue::named)]
    pub file: PathBuf,
    /// Optional subtree.
    #[facet(figue::named, default)]
    pub folder: Option<FavoriteFolderId>,
    /// Write the reviewed export.
    #[facet(figue::named, default)]
    pub confirm: bool,
    /// Require the current library revision. Required with --confirm.
    #[facet(figue::named, default)]
    pub revision: Option<u64>,
}

impl FavoritesExportArgs {
    pub(crate) fn invoke(
        self,
        executor: &CloudTerrastodonExecutor,
        store: &FavoritesStore,
        library: &FavoritesLibrary,
    ) -> Result<CliOutput> {
        let export = library.export(self.folder)?;
        if self.confirm {
            ensure!(
                self.revision == Some(library.revision()),
                "Review this export first and specify its --revision"
            );
            executor
                .cancellation()
                .with_deferral("Exporting favorites", |_| {
                    store.write_export(&self.file, &export)
                })?;
        }
        Ok(FavoritesReport {
            revision: library.revision(),
            preview: !self.confirm,
            message: "This export includes sensitive names, destinations and account IDs.".into(),
            items: export.list(None, "")?,
            imported: Default::default(),
        }
        .output())
    }
}
