use crate::FavoriteFolderId;
use crate::FavoritesLibrary;
use crate::FavoritesReport;
use crate::FavoritesStore;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use eyre::eyre;
use facet::Facet;

/// Preview or apply a stable sort by name.
#[derive(Debug, Clone, Facet)]
pub struct FavoritesSortArgs {
    /// Folder to sort.
    #[facet(figue::named)]
    pub folder: FavoriteFolderId,
    /// Apply the reviewed order.
    #[facet(figue::named, default)]
    pub confirm: bool,
    /// Require the current library revision. Required with --confirm.
    #[facet(figue::named, default)]
    pub revision: Option<u64>,
}

impl FavoritesSortArgs {
    pub(crate) fn invoke(
        self,
        executor: &CloudTerrastodonExecutor,
        store: &FavoritesStore,
        library: &FavoritesLibrary,
    ) -> Result<CliOutput> {
        let draft = library.sort(self.folder)?;
        let ids = draft
            .folder(self.folder)
            .ok_or_else(|| eyre!("Folder unavailable"))?
            .children
            .clone();
        Ok(FavoritesReport::finish(
            store,
            executor,
            draft,
            self.revision,
            Some(self.confirm),
            "Sort by name".into(),
            ids,
        )?
        .output())
    }
}
