use crate::FavoriteItemId;
use crate::FavoritesLibrary;
use crate::FavoritesStore;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;

/// Inspect a saved location or folder.
#[derive(Debug, Clone, Facet)]
pub struct FavoritesShowArgs {
    /// Item ID, bar or other.
    #[facet(figue::positional)]
    pub id: FavoriteItemId,
}

impl FavoritesShowArgs {
    pub(crate) fn invoke(
        self,
        _executor: &CloudTerrastodonExecutor,
        _store: &FavoritesStore,
        library: &FavoritesLibrary,
    ) -> Result<CliOutput> {
        Ok(CliOutput::facet(library.row(self.id)?))
    }
}
