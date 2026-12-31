use crate::FavoriteId;
use crate::FavoritesLibrary;
use crate::FavoritesReport;
use crate::FavoritesStore;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;

/// Remove a favorite without affecting the destination.
#[derive(Debug, Clone, Facet)]
pub struct FavoritesRemoveArgs {
    /// Favorite ID.
    #[facet(figue::positional)]
    pub id: FavoriteId,
    /// Apply only if the library is still at this revision.
    #[facet(figue::named, default)]
    pub revision: Option<u64>,
}

impl FavoritesRemoveArgs {
    pub(crate) fn invoke(
        self,
        executor: &CloudTerrastodonExecutor,
        store: &FavoritesStore,
        library: &FavoritesLibrary,
    ) -> Result<CliOutput> {
        let draft = library.remove(&[self.id.into()], false)?;
        Ok(FavoritesReport::finish(
            store,
            executor,
            draft,
            self.revision,
            None,
            format!("Remove {}", self.id),
            vec![],
        )?
        .output())
    }
}
