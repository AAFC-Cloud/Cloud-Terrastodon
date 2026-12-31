use crate::favorite_operation::FavoriteOperation;
use cloud_terrastodon_shell::FavoriteFolderId;
use cloud_terrastodon_shell::FavoriteItemId;
use cloud_terrastodon_shell::FavoriteRow;
use cloud_terrastodon_shell::FavoritesLibrary;
use cloud_terrastodon_shell::FavoritesStore;
use eyre::Result;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

/// Keep the exact draft the user inspected, including freshly allocated import
/// identities. Import never re-reads a possibly edited file at confirmation.
pub(crate) struct ReviewedFavorites {
    pub library: Arc<FavoritesLibrary>,
    pub rows: Vec<FavoriteRow>,
    pub imported_from: BTreeMap<FavoriteItemId, FavoriteItemId>,
    pub duplicate_group: BTreeMap<FavoriteItemId, usize>,
}

impl ReviewedFavorites {
    pub fn prepare(
        current: Arc<FavoritesLibrary>,
        operation: FavoriteOperation,
        folder: FavoriteFolderId,
        all: bool,
        path: &Path,
    ) -> Result<Self> {
        let mut imported_from = BTreeMap::new();
        let mut duplicate_group = BTreeMap::new();
        let (library, rows) = match operation {
            FavoriteOperation::Sort => {
                let draft = current.sort(folder)?;
                let rows = draft.list(Some(folder), "")?;
                (Arc::new(draft), rows)
            }
            FavoriteOperation::Duplicates => {
                let mut rows = Vec::new();
                for (index, group) in current.duplicates().into_iter().enumerate() {
                    for id in group {
                        duplicate_group.insert(id.into(), index + 1);
                        rows.push(current.row(id.into())?);
                    }
                }
                (current, rows)
            }
            FavoriteOperation::Export => {
                let export = current.export((!all).then_some(folder))?;
                let mut rows = export.list(None, "")?;
                rows.retain(|row| !row.id.is_root());
                (Arc::new(export), rows)
            }
            FavoriteOperation::Import => {
                let source = FavoritesStore::read_import(path)?;
                let (draft, mapping) = current.merge(&source, (!all).then_some(folder))?;
                let mut rows = Vec::with_capacity(mapping.len());
                for (old, _) in source.tree() {
                    if let Some(&new) = mapping.get(&old) {
                        imported_from.insert(new, old);
                        rows.push(draft.row(new)?);
                    }
                }
                (Arc::new(draft), rows)
            }
        };
        Ok(Self {
            library,
            rows,
            imported_from,
            duplicate_group,
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_shell::NavigationAddress;

    #[test]
    fn favorites_import_commits_exactly_the_reviewed_tree_and_preserves_intentional_copies()
    -> Result<()> {
        let temp = tempfile::tempdir()?;
        let path = temp.path().join("incoming.json");
        let store = FavoritesStore::new(temp.path().join("store"));
        let (current, keep) =
            store
                .load()?
                .add(FavoriteFolderId::Bar, "Books", NavigationAddress::Notebooks)?;
        let current = Arc::new(store.commit(current)?);
        let (source, folder) =
            FavoritesLibrary::default().add_folder(FavoriteFolderId::Other, "Review")?;
        let (source, id) = source.add(folder, "Reference", NavigationAddress::Notebooks)?;
        store.write_export(&path, &source)?;
        let review = ReviewedFavorites::prepare(
            current.clone(),
            FavoriteOperation::Import,
            FavoriteFolderId::Bar,
            true,
            &path,
        )?;
        assert_eq!(review.rows.len(), 2);
        let imported = review
            .rows
            .iter()
            .find(|row| row.name == "Reference")
            .unwrap();
        let remapped = imported.id.favorite().unwrap();
        assert_ne!(remapped, id);
        assert_eq!(review.imported_from[&imported.id], id.into());
        assert_ne!(imported.parent, Some(folder));
        assert!(imported.path.ends_with("Review"));
        assert_eq!(store.load()?.revision(), current.revision());
        // A different file appearing before confirmation must have no effect.
        std::fs::write(&path, FavoritesLibrary::default().encode()?)?;
        let committed = Arc::new(store.commit(Arc::unwrap_or_clone(review.library))?);
        assert_eq!(committed.favorite(remapped).unwrap().name, "Reference");
        let duplicates = ReviewedFavorites::prepare(
            committed.clone(),
            FavoriteOperation::Duplicates,
            FavoriteFolderId::Bar,
            true,
            &path,
        )?;
        assert_eq!(duplicates.rows.len(), 2);
        assert_eq!(
            duplicates.duplicate_group[&remapped.into()],
            duplicates.duplicate_group[&keep.into()]
        );
        assert!(committed.remove_duplicates(&[keep, remapped]).is_err());
        let result = store.commit(committed.remove_duplicates(&[remapped])?)?;
        assert!(result.favorite(keep).is_some());
        assert!(
            result
                .folder(imported.parent.unwrap())
                .unwrap()
                .children
                .is_empty()
        );
        Ok(())
    }
}
