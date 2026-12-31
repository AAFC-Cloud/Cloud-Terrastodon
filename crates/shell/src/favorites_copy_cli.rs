use crate::FavoriteFolderId;
use crate::FavoriteItemId;
use crate::FavoritesLibrary;
use crate::FavoritesReport;
use crate::FavoritesStore;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;

/// Copy an item or complete subtree with fresh IDs.
#[derive(Debug, Clone, Facet)]
pub struct FavoritesCopyArgs {
    /// Item ID.
    #[facet(figue::positional)]
    pub id: FavoriteItemId,
    /// Destination folder.
    #[facet(figue::named)]
    pub folder: FavoriteFolderId,
    /// Insert before this child.
    #[facet(figue::named, default)]
    pub before: Option<FavoriteItemId>,
    /// Copy the reviewed subtree at the specified revision.
    #[facet(figue::named, default)]
    pub confirm: bool,
    /// Require the current library revision. Required with --confirm.
    #[facet(figue::named, default)]
    pub revision: Option<u64>,
}

impl FavoritesCopyArgs {
    pub(crate) fn invoke(
        self,
        executor: &CloudTerrastodonExecutor,
        store: &FavoritesStore,
        library: &FavoritesLibrary,
    ) -> Result<CliOutput> {
        let draft = library.copy_items(&[self.id], self.folder, self.before)?;
        let ids = draft
            .tree()
            .into_iter()
            .filter_map(|(item, _)| library.name(item).is_none().then_some(item))
            .collect();
        Ok(FavoritesReport::finish(
            store,
            executor,
            draft,
            self.revision,
            Some(self.confirm),
            "Copy to new IDs".into(),
            ids,
        )?
        .output())
    }
}
