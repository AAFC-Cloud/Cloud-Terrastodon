use crate::FavoriteFolderId;
use crate::FavoritesLibrary;
use crate::FavoritesReport;
use crate::FavoritesStore;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;

/// Preview removal of a populated folder or remove an empty folder.
#[derive(Debug, Clone, Facet)]
pub struct FavoritesFolderRemoveArgs {
    /// Folder ID.
    #[facet(figue::positional)]
    pub id: FavoriteFolderId,
    /// Confirm recursive removal at the specified revision.
    #[facet(figue::named, default)]
    pub confirm: bool,
    /// Require the current library revision. Required with --confirm.
    #[facet(figue::named, default)]
    pub revision: Option<u64>,
}

impl FavoritesFolderRemoveArgs {
    pub(crate) fn invoke(
        self,
        executor: &CloudTerrastodonExecutor,
        store: &FavoritesStore,
        library: &FavoritesLibrary,
    ) -> Result<CliOutput> {
        let count = library.removal_count(&[self.id.into()])?;
        let draft = library.remove(&[self.id.into()], true)?;
        let mut report = FavoritesReport::finish(
            store,
            executor,
            draft,
            self.revision,
            (count > 1).then_some(self.confirm),
            format!("Remove folder and {} descendants", count - 1),
            vec![],
        )?;
        if report.preview {
            report.items.push(library.row(self.id.into())?);
        }
        Ok(report.output())
    }
}
