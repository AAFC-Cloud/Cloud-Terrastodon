use crate::FavoriteFolderId;
use crate::FavoriteItemId;
use crate::FavoritesLibrary;
use crate::FavoritesReport;
use crate::FavoritesStore;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;

/// Move a saved item, optionally placing it before a sibling.
#[derive(Debug, Clone, Facet)]
pub struct FavoritesMoveArgs {
    /// Item ID.
    #[facet(figue::positional)]
    pub id: FavoriteItemId,
    /// Destination folder.
    #[facet(figue::named)]
    pub folder: FavoriteFolderId,
    /// Insert before this child of the destination.
    #[facet(figue::named, default)]
    pub before: Option<FavoriteItemId>,
    /// Apply only if the library is still at this revision.
    #[facet(figue::named, default)]
    pub revision: Option<u64>,
}

impl FavoritesMoveArgs {
    pub(crate) fn invoke(
        self,
        executor: &CloudTerrastodonExecutor,
        store: &FavoritesStore,
        library: &FavoritesLibrary,
    ) -> Result<CliOutput> {
        let draft = library.move_items(&[self.id], self.folder, self.before)?;
        Ok(FavoritesReport::finish(
            store,
            executor,
            draft,
            self.revision,
            None,
            "Move favorite".into(),
            vec![self.id],
        )?
        .output())
    }
}
