use crate::FavoriteFolderId;
use crate::FavoritesLibrary;
use crate::FavoritesReport;
use crate::FavoritesStore;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;

/// Create a folder.
#[derive(Debug, Clone, Facet)]
pub struct FavoritesFolderAddArgs {
    /// Folder name.
    #[facet(figue::named)]
    pub name: String,
    /// Parent folder, bar or other.
    #[facet(figue::named)]
    pub folder: FavoriteFolderId,
    /// Apply only if the library is still at this revision.
    #[facet(figue::named, default)]
    pub revision: Option<u64>,
}

impl FavoritesFolderAddArgs {
    pub(crate) fn invoke(
        self,
        executor: &CloudTerrastodonExecutor,
        store: &FavoritesStore,
        library: &FavoritesLibrary,
    ) -> Result<CliOutput> {
        let (draft, id) = library.add_folder(self.folder, &self.name)?;
        Ok(FavoritesReport::finish(
            store,
            executor,
            draft,
            self.revision,
            None,
            "Add folder".into(),
            vec![id.into()],
        )?
        .output())
    }
}
