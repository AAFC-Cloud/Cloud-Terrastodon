use crate::FavoriteFolderId;
use crate::FavoritesLibrary;
use crate::FavoritesReport;
use crate::FavoritesStore;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;

/// Rename a folder.
#[derive(Debug, Clone, Facet)]
pub struct FavoritesFolderRenameArgs {
    /// Folder ID.
    #[facet(figue::positional)]
    pub id: FavoriteFolderId,
    /// New name.
    #[facet(figue::named)]
    pub name: String,
    /// Apply only if the library is still at this revision.
    #[facet(figue::named, default)]
    pub revision: Option<u64>,
}

impl FavoritesFolderRenameArgs {
    pub(crate) fn invoke(
        self,
        executor: &CloudTerrastodonExecutor,
        store: &FavoritesStore,
        library: &FavoritesLibrary,
    ) -> Result<CliOutput> {
        let draft = library.rename_folder(self.id, &self.name)?;
        Ok(FavoritesReport::finish(
            store,
            executor,
            draft,
            self.revision,
            None,
            "Rename folder".into(),
            vec![self.id.into()],
        )?
        .output())
    }
}
