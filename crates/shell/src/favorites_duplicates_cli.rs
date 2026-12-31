use crate::FavoriteId;
use crate::FavoritesLibrary;
use crate::FavoritesReport;
use crate::FavoritesStore;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;

/// Review copies with the same format, account and destination.
#[derive(Debug, Clone, Facet)]
pub struct FavoritesDuplicatesArgs {
    /// Repeated IDs of copies to remove. Keep at least one copy of each location.
    #[facet(figue::named, default)]
    pub remove: Vec<FavoriteId>,
    /// Remove the specified copies at the reviewed revision.
    #[facet(figue::named, default)]
    pub confirm: bool,
    /// Require the current library revision. Required with --confirm.
    #[facet(figue::named, default)]
    pub revision: Option<u64>,
}

impl FavoritesDuplicatesArgs {
    pub(crate) fn invoke(
        self,
        executor: &CloudTerrastodonExecutor,
        store: &FavoritesStore,
        library: &FavoritesLibrary,
    ) -> Result<CliOutput> {
        let groups = library.duplicates();
        if self.remove.is_empty() {
            let rows = groups
                .into_iter()
                .map(|ids| {
                    ids.into_iter()
                        .map(|id| library.row(id.into()))
                        .collect::<Result<Vec<_>>>()
                })
                .collect::<Result<Vec<_>>>()?;
            return Ok(CliOutput::facet(rows));
        }
        let draft = library.remove_duplicates(&self.remove)?;
        let mut report = FavoritesReport::finish(
            store,
            executor,
            draft,
            self.revision,
            Some(self.confirm),
            format!("Remove {} duplicate locations", self.remove.len()),
            vec![],
        )?;
        if report.preview {
            report.items = self
                .remove
                .iter()
                .map(|id| library.row((*id).into()))
                .collect::<Result<Vec<_>>>()?;
        }
        Ok(report.output())
    }
}
