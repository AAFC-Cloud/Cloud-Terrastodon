use crate::FavoriteFolderId;
use crate::FavoritesLibrary;
use crate::FavoritesStore;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;

/// List saved locations and folders. Omit --folder to search both roots.
#[derive(Debug, Clone, Facet)]
pub struct FavoritesListArgs {
    /// Restrict the listing to the immediate children of bar, other or a folder ID.
    #[facet(figue::named, default)]
    pub folder: Option<FavoriteFolderId>,
    /// Match a name, address or folder path.
    #[facet(figue::named, default)]
    pub search: Option<String>,
}

impl FavoritesListArgs {
    pub(crate) fn invoke(
        self,
        _executor: &CloudTerrastodonExecutor,
        _store: &FavoritesStore,
        library: &FavoritesLibrary,
    ) -> Result<CliOutput> {
        let items = library.list(self.folder, self.search.as_deref().unwrap_or_default())?;
        Ok(CliOutput::facet(items))
    }
}
