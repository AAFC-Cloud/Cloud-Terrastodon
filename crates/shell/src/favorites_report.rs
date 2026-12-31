use crate::FavoriteItemId;
use crate::FavoriteRow;
use crate::FavoritesLibrary;
use crate::FavoritesStore;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use std::collections::BTreeMap;

/// A preview or committed update. A preview reports the base revision so the
/// user can explicitly confirm a bulk change against it.
#[derive(Debug, Facet)]
pub struct FavoritesReport {
    pub revision: u64,
    pub preview: bool,
    pub message: String,
    pub items: Vec<FavoriteRow>,
    pub imported: BTreeMap<FavoriteItemId, FavoriteItemId>,
}

impl FavoritesReport {
    pub(crate) fn finish(
        store: &FavoritesStore,
        executor: &CloudTerrastodonExecutor,
        draft: FavoritesLibrary,
        revision: Option<u64>,
        confirm: Option<bool>,
        message: String,
        ids: Vec<FavoriteItemId>,
    ) -> Result<Self> {
        ensure!(
            revision.is_none_or(|revision| revision == draft.revision()),
            "Favorites changed. Review the current revision."
        );
        ensure!(
            confirm != Some(true) || revision.is_some(),
            "Specify the reviewed --revision with --confirm"
        );
        let preview = confirm == Some(false);
        let library = if preview {
            draft
        } else {
            executor
                .cancellation()
                .with_deferral("Saving favorites", |_| store.commit(draft))?
        };
        let items = ids
            .into_iter()
            .map(|id| library.row(id))
            .collect::<Result<Vec<_>>>()?;
        Ok(Self {
            revision: library.revision(),
            preview,
            message,
            items,
            imported: BTreeMap::new(),
        })
    }

    pub(crate) fn output(self) -> CliOutput {
        CliOutput::facet(self)
    }
}
cloud_terrastodon_registry::register_thing!(FavoritesReport);
