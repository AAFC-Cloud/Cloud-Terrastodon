use crate::FavoriteFolderId;
use crate::FavoritesLibrary;
use crate::FavoritesReport;
use crate::FavoritesStore;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;
use std::path::PathBuf;

/// Preview or merge a native export with fresh IDs.
#[derive(Debug, Clone, Facet)]
pub struct FavoritesImportArgs {
    /// Input file.
    #[facet(figue::named)]
    pub file: PathBuf,
    /// Destination. Omit to preserve the two roots.
    #[facet(figue::named, default)]
    pub folder: Option<FavoriteFolderId>,
    /// Merge at the reviewed revision.
    #[facet(figue::named, default)]
    pub confirm: bool,
    /// Require the current library revision. Required with --confirm.
    #[facet(figue::named, default)]
    pub revision: Option<u64>,
}

impl FavoritesImportArgs {
    pub(crate) fn invoke(
        self,
        executor: &CloudTerrastodonExecutor,
        store: &FavoritesStore,
        library: &FavoritesLibrary,
    ) -> Result<CliOutput> {
        let import = FavoritesStore::read_import(&self.file)?;
        let (draft, mapping) = library.merge(&import, self.folder)?;
        let ids = mapping.values().copied().collect();
        let mut report = FavoritesReport::finish(
            store,
            executor,
            draft,
            self.revision,
            Some(self.confirm),
            "Import with new IDs. Review pinned accounts before opening.".into(),
            ids,
        )?;
        report.imported = mapping;
        Ok(report.output())
    }
}
