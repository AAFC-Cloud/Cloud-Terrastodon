use crate::Favorite;
use crate::FavoriteFolder;
use crate::FavoriteFolderId;
use crate::FavoriteFormat;
use crate::FavoriteId;
use crate::FavoriteItemId;
use crate::FavoriteRow;
use crate::NavigationAddress;
use crate::favorites_document::FavoritesDocument;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use eyre::eyre;
use std::collections::BTreeMap;
use std::collections::HashMap;
use std::collections::HashSet;

/// An immutable, validated tree. Parent and normalized location indexes are
/// derived from the only source of ordering, each folder's list of children.
/// Edits return a new draft based on the same revision for optimistic commit.
#[derive(Clone, Debug, Default)]
pub struct FavoritesLibrary {
    document: FavoritesDocument,
    parents: HashMap<FavoriteItemId, FavoriteFolderId>,
    locations: HashMap<NavigationAddress, Vec<FavoriteId>>,
    // Reuse the validated CLI or HTTPS text for large searches. This index is never serialized.
    addresses: HashMap<FavoriteId, String>,
}

impl FavoritesLibrary {
    pub fn decode(bytes: &[u8]) -> Result<Self> {
        let document = facet_json::from_slice::<FavoritesDocument>(bytes)
            .map_err(|_| eyre!("Invalid favorites document. Check its format and version."))?;
        Self::checked(document)
    }

    pub fn encode(&self) -> Result<Vec<u8>> {
        Ok(facet_json::to_string_pretty(&self.document)
            .wrap_err("Encoding favorites")?
            .into_bytes())
    }

    fn checked(document: FavoritesDocument) -> Result<Self> {
        ensure!(
            document.version == FavoritesDocument::VERSION,
            "Unsupported favorites version {}",
            document.version
        );
        let mut parents = HashMap::new();
        let mut addresses = HashMap::with_capacity(document.favorites.len());
        let mut locations = HashMap::<NavigationAddress, Vec<FavoriteId>>::new();
        let mut pending = Vec::from(FavoriteFolderId::ROOTS);
        pending.reverse();
        while let Some(id) = pending.pop() {
            let folder = document
                .folders
                .get(&id)
                .ok_or_else(|| eyre!("Unknown folder {id}"))?;
            Self::validate_name(&folder.name)?;
            if let Some(expected) = id.root_name() {
                ensure!(folder.name == expected, "Cannot rename a root folder");
            }
            let mut seen = HashSet::new();
            for &item in &folder.children {
                ensure!(!item.is_root(), "Root folders cannot be moved");
                ensure!(
                    parents.insert(item, id).is_none(),
                    "Every item must have one parent. Check for cycles or repeated children."
                );
                match item {
                    FavoriteItemId::Folder(child) => pending.push(child),
                    FavoriteItemId::Favorite(child) => {
                        let favorite = document
                            .favorites
                            .get(&child)
                            .ok_or_else(|| eyre!("Unknown favorite {child}"))?;
                        Self::validate_name(&favorite.name)?;
                        let text = favorite
                            .address
                            .validated_text()
                            .map_err(|_| eyre!("Favorite {child} has an invalid address"))?;
                        addresses.insert(child, text);
                        let identity = favorite.address.identity();
                        ensure!(
                            seen.insert(identity.clone()),
                            "This folder already contains that location"
                        );
                        locations.entry(identity).or_default().push(child);
                    }
                }
            }
        }
        ensure!(
            parents.len() + 2 == document.folders.len() + document.favorites.len(),
            "Unreachable favorites or cyclic folders"
        );
        Ok(Self {
            document,
            parents,
            locations,
            addresses,
        })
    }

    fn validate_name(name: &str) -> Result<()> {
        ensure!(
            !name.is_empty() && name == name.trim() && !name.contains(char::is_control),
            "Use a nonempty name without surrounding whitespace or control characters"
        );
        Ok(())
    }

    pub fn revision(&self) -> u64 {
        self.document.revision
    }

    pub(crate) fn committed(mut self, expected: u64) -> Result<Self> {
        ensure!(
            self.revision() == expected,
            "This draft has an older revision. Reload favorites and try again."
        );
        self.document.revision = expected
            .checked_add(1)
            .ok_or_else(|| eyre!("Favorites revision exhausted"))?;
        Ok(self)
    }

    pub fn restoring(&self, previous: &Self) -> Result<Self> {
        ensure!(
            previous.revision().checked_add(1) == Some(self.revision()),
            "Favorites changed after this edit. Undo is unavailable."
        );
        let mut draft = previous.clone();
        draft.document.revision = self.revision();
        Ok(draft)
    }

    pub fn folder(&self, id: FavoriteFolderId) -> Option<&FavoriteFolder> {
        self.document.folders.get(&id)
    }
    pub fn favorite(&self, id: FavoriteId) -> Option<&Favorite> {
        self.document.favorites.get(&id)
    }
    pub fn parent(&self, item: FavoriteItemId) -> Option<FavoriteFolderId> {
        self.parents.get(&item).copied()
    }
    pub fn name(&self, item: FavoriteItemId) -> Option<&str> {
        Some(match item {
            FavoriteItemId::Folder(id) => self.folder(id)?.name.as_str(),
            FavoriteItemId::Favorite(id) => self.favorite(id)?.name.as_str(),
        })
    }

    pub fn matches(&self, address: &NavigationAddress) -> &[FavoriteId] {
        self.locations
            .get(&address.identity())
            .map_or(&[], Vec::as_slice)
    }

    pub fn duplicates(&self) -> Vec<Vec<FavoriteId>> {
        let mut groups: Vec<_> = self
            .locations
            .values()
            .filter(|group| group.len() > 1)
            .cloned()
            .collect();
        groups.sort();
        groups
    }

    pub fn path(&self, id: FavoriteFolderId) -> String {
        let mut names = Vec::new();
        let mut next = Some(id);
        while let Some(current) = next {
            if let Some(folder) = self.folder(current) {
                names.push(folder.name.as_str());
            }
            next = self.parent(current.into());
        }
        names.reverse();
        names.join(" / ")
    }

    /// Iterative preorder for arbitrary folder depths.
    pub fn tree(&self) -> Vec<(FavoriteItemId, usize)> {
        let mut items = Vec::new();
        let mut pending: Vec<_> = FavoriteFolderId::ROOTS
            .into_iter()
            .rev()
            .map(|id| (FavoriteItemId::Folder(id), 0))
            .collect();
        while let Some((item, depth)) = pending.pop() {
            items.push((item, depth));
            if let Some(folder) = item.folder().and_then(|id| self.folder(id)) {
                pending.extend(
                    folder
                        .children
                        .iter()
                        .rev()
                        .map(|child| (*child, depth + 1)),
                );
            }
        }
        items
    }

    pub fn row(&self, id: FavoriteItemId) -> Result<FavoriteRow> {
        let parent = self.parent(id);
        let favorite = id.favorite().and_then(|id| self.favorite(id));
        Ok(FavoriteRow {
            id,
            parent,
            name: self
                .name(id)
                .ok_or_else(|| eyre!("No such item {id}"))?
                .to_owned(),
            path: parent.map(|id| self.path(id)).unwrap_or_default(),
            format: favorite.map(|f| FavoriteFormat::of(&f.address)),
            address: id
                .favorite()
                .and_then(|id| self.addresses.get(&id).cloned()),
            scope: favorite.map(|f| f.address.scope_label()),
            revision: self.revision(),
        })
    }

    pub fn list(&self, folder: Option<FavoriteFolderId>, search: &str) -> Result<Vec<FavoriteRow>> {
        let search = search.trim().to_lowercase();
        let ids = match folder {
            Some(id) => self
                .folder(id)
                .ok_or_else(|| eyre!("No such folder"))?
                .children
                .clone(),
            None => self.tree().into_iter().map(|(item, _)| item).collect(),
        };
        let mut rows = Vec::new();
        for id in ids {
            let row = self.row(id)?;
            if search.is_empty()
                || [
                    &row.name,
                    &row.path,
                    row.address.as_deref().unwrap_or_default(),
                ]
                .iter()
                .any(|value| value.to_lowercase().contains(&search))
            {
                rows.push(row);
            }
        }
        Ok(rows)
    }

    fn insert(
        document: &mut FavoritesDocument,
        folder: FavoriteFolderId,
        items: &[FavoriteItemId],
        before: Option<FavoriteItemId>,
    ) -> Result<()> {
        let children = &mut document
            .folders
            .get_mut(&folder)
            .ok_or_else(|| eyre!("Destination folder unavailable"))?
            .children;
        let index = if let Some(before) = before {
            children
                .iter()
                .position(|item| *item == before)
                .ok_or_else(|| {
                    eyre!(
                        "Choose an insertion point in the destination folder outside the selection"
                    )
                })?
        } else {
            children.len()
        };
        children.splice(index..index, items.iter().copied());
        Ok(())
    }

    pub fn add_folder(
        &self,
        parent: FavoriteFolderId,
        name: &str,
    ) -> Result<(Self, FavoriteFolderId)> {
        let mut document = self.document.clone();
        let id = FavoriteFolderId::new();
        document.folders.insert(
            id,
            FavoriteFolder {
                name: name.trim().to_owned(),
                children: Vec::new(),
            },
        );
        Self::insert(&mut document, parent, &[id.into()], None)?;
        Ok((Self::checked(document)?, id))
    }

    pub fn add(
        &self,
        parent: FavoriteFolderId,
        name: &str,
        address: NavigationAddress,
    ) -> Result<(Self, FavoriteId)> {
        let mut document = self.document.clone();
        let id = FavoriteId::new();
        document.favorites.insert(
            id,
            Favorite {
                name: name.trim().to_owned(),
                address,
            },
        );
        Self::insert(&mut document, parent, &[id.into()], None)?;
        Ok((Self::checked(document)?, id))
    }

    pub fn rename_folder(&self, id: FavoriteFolderId, name: &str) -> Result<Self> {
        ensure!(id.root_name().is_none(), "Root folders cannot be renamed");
        let mut document = self.document.clone();
        document
            .folders
            .get_mut(&id)
            .ok_or_else(|| eyre!("Unknown folder"))?
            .name = name.trim().to_owned();
        Self::checked(document)
    }

    pub fn edit(
        &self,
        id: FavoriteId,
        folder: FavoriteFolderId,
        name: &str,
        address: NavigationAddress,
    ) -> Result<Self> {
        let mut document = self.document.clone();
        let favorite = document
            .favorites
            .get_mut(&id)
            .ok_or_else(|| eyre!("Favorite was removed"))?;
        favorite.name = name.trim().to_owned();
        favorite.address = address;
        if self.parent(id.into()) != Some(folder) {
            self.detach(&mut document, &[id.into()])?;
            Self::insert(&mut document, folder, &[id.into()], None)?;
        }
        Self::checked(document)
    }

    /// Keep roots of the selection in their displayed tree order. Selected
    /// descendants travel with their selected ancestor exactly once.
    fn selected(&self, items: &[FavoriteItemId]) -> Result<Vec<FavoriteItemId>> {
        ensure!(!items.is_empty(), "Select at least one item");
        ensure!(
            items.iter().all(|id| self.parent(*id).is_some()),
            "Cannot change a root or unavailable item"
        );
        let selected: HashSet<_> = items.iter().copied().collect();
        let mut next_depth = None;
        let mut ordered = Vec::new();
        for (id, depth) in self.tree() {
            if next_depth.is_some_and(|d| depth > d) {
                continue;
            }
            next_depth = None;
            if selected.contains(&id) {
                next_depth = Some(depth);
                ordered.push(id);
            }
        }
        Ok(ordered)
    }

    fn detach(&self, document: &mut FavoritesDocument, items: &[FavoriteItemId]) -> Result<()> {
        let removed: HashSet<_> = items.iter().copied().collect();
        let folders: HashSet<_> = items.iter().filter_map(|id| self.parent(*id)).collect();
        for parent in folders {
            document
                .folders
                .get_mut(&parent)
                .ok_or_else(|| eyre!("Missing parent"))?
                .children
                .retain(|id| !removed.contains(id));
        }
        Ok(())
    }

    fn descendants(&self, items: &[FavoriteItemId]) -> Vec<FavoriteItemId> {
        let mut all = items.to_vec();
        let mut index = 0;
        while let Some(item) = all.get(index).copied() {
            if let Some(folder) = item.folder().and_then(|id| self.folder(id)) {
                all.extend(&folder.children);
            }
            index += 1;
        }
        all
    }

    pub fn removal_count(&self, items: &[FavoriteItemId]) -> Result<usize> {
        Ok(self.descendants(&self.selected(items)?).len())
    }

    pub fn remove_duplicates(&self, ids: &[FavoriteId]) -> Result<Self> {
        let removed: HashSet<_> = ids.iter().copied().collect();
        ensure!(!removed.is_empty(), "Choose a duplicate to remove");
        for id in &removed {
            let favorite = self
                .favorite(*id)
                .ok_or_else(|| eyre!("Copy unavailable"))?;
            ensure!(
                self.matches(&favorite.address)
                    .iter()
                    .any(|candidate| !removed.contains(candidate)),
                "Keep at least one copy of each address"
            );
        }
        self.remove(
            &ids.iter().copied().map(Into::into).collect::<Vec<_>>(),
            false,
        )
    }

    pub fn remove(&self, items: &[FavoriteItemId], recursive: bool) -> Result<Self> {
        let selection = self.selected(items)?;
        let descendants = self.descendants(&selection);
        ensure!(
            recursive || selection.len() == descendants.len(),
            "Confirm removal of nonempty folders and their children"
        );
        let mut document = self.document.clone();
        self.detach(&mut document, &selection)?;
        for id in descendants {
            match id {
                FavoriteItemId::Folder(id) => {
                    document.folders.remove(&id);
                }
                FavoriteItemId::Favorite(id) => {
                    document.favorites.remove(&id);
                }
            }
        }
        Self::checked(document)
    }

    pub fn move_items(
        &self,
        items: &[FavoriteItemId],
        folder: FavoriteFolderId,
        before: Option<FavoriteItemId>,
    ) -> Result<Self> {
        let items = self.selected(items)?;
        ensure!(
            !self.descendants(&items).contains(&folder.into()),
            "Cannot move a folder into its own subtree"
        );
        let mut document = self.document.clone();
        self.detach(&mut document, &items)?;
        Self::insert(&mut document, folder, &items, before)?;
        Self::checked(document)
    }

    pub fn sort(&self, folder: FavoriteFolderId) -> Result<Self> {
        let mut document = self.document.clone();
        document
            .folders
            .get_mut(&folder)
            .ok_or_else(|| eyre!("Unknown folder"))?
            .children
            .sort_by_cached_key(|item| self.name(*item).unwrap_or_default().to_lowercase());
        Self::checked(document)
    }

    /// Copy a reviewed subtree without sharing any durable IDs with the source.
    fn copy_into(
        &self,
        document: &mut FavoritesDocument,
        items: &[FavoriteItemId],
        folder: FavoriteFolderId,
        before: Option<FavoriteItemId>,
    ) -> Result<BTreeMap<FavoriteItemId, FavoriteItemId>> {
        let mut remap = BTreeMap::new();
        for item in self.descendants(items).into_iter().rev() {
            let fresh = match item {
                FavoriteItemId::Favorite(id) => {
                    let new = FavoriteId::new();
                    document.favorites.insert(
                        new,
                        self.favorite(id)
                            .ok_or_else(|| eyre!("Missing favorite"))?
                            .clone(),
                    );
                    FavoriteItemId::Favorite(new)
                }
                FavoriteItemId::Folder(id) => {
                    let new = FavoriteFolderId::new();
                    let mut folder = self
                        .folder(id)
                        .ok_or_else(|| eyre!("Missing folder"))?
                        .clone();
                    for child in &mut folder.children {
                        *child = *remap.get(child).ok_or_else(|| eyre!("Unresolved child"))?;
                    }
                    document.folders.insert(new, folder);
                    FavoriteItemId::Folder(new)
                }
            };
            remap.insert(item, fresh);
        }
        let copied = items
            .iter()
            .map(|id| remap.get(id).copied().ok_or_else(|| eyre!("Missing item")))
            .collect::<Result<Vec<_>>>()?;
        Self::insert(document, folder, &copied, before)?;
        Ok(remap)
    }

    pub fn copy_items(
        &self,
        items: &[FavoriteItemId],
        folder: FavoriteFolderId,
        before: Option<FavoriteItemId>,
    ) -> Result<Self> {
        let items = self.selected(items)?;
        let mut document = self.document.clone();
        self.copy_into(&mut document, &items, folder, before)?;
        Self::checked(document)
    }

    pub fn export(&self, folder: Option<FavoriteFolderId>) -> Result<Self> {
        let mut document = self.document.clone();
        if let Some(id) = folder {
            let source = self
                .folder(id)
                .ok_or_else(|| eyre!("Unknown export folder"))?;
            let keep = if id.root_name().is_some() {
                source.children.clone()
            } else {
                vec![id.into()]
            };
            let items: HashSet<_> = self.descendants(&keep).into_iter().collect();
            document
                .favorites
                .retain(|key, _| items.contains(&(*key).into()));
            document
                .folders
                .retain(|key, _| items.contains(&(*key).into()) || key.root_name().is_some());
            for root in FavoriteFolderId::ROOTS {
                if let Some(folder) = document.folders.get_mut(&root) {
                    folder.children.clear();
                }
            }
            let root = if id == FavoriteFolderId::Other {
                id
            } else {
                FavoriteFolderId::Bar
            };
            Self::insert(&mut document, root, &keep, None)?;
        }
        document.revision = 0;
        Self::checked(document)
    }

    pub fn merge(
        &self,
        import: &Self,
        destination: Option<FavoriteFolderId>,
    ) -> Result<(Self, BTreeMap<FavoriteItemId, FavoriteItemId>)> {
        let mut document = self.document.clone();
        let mut mapping = BTreeMap::new();
        for root in FavoriteFolderId::ROOTS {
            let source = import
                .folder(root)
                .ok_or_else(|| eyre!("Missing import root"))?;
            mapping.extend(import.copy_into(
                &mut document,
                &source.children,
                destination.unwrap_or(root),
                None,
            )?);
        }
        Ok((Self::checked(document)?, mapping))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn favorites_moves_preserve_order_and_reject_cycles_before_publish() -> Result<()> {
        let (library, parent) =
            FavoritesLibrary::default().add_folder(FavoriteFolderId::Bar, "Reviews")?;
        let (library, child) = library.add_folder(parent, "Child")?;
        let (library, item) = library.add(child, "Alpha", NavigationAddress::Organizations)?;
        let (library, before) = library.add(
            FavoriteFolderId::Other,
            "Beta",
            NavigationAddress::Notebooks,
        )?;
        assert!(library.move_items(&[parent.into()], child, None).is_err());
        assert!(library.remove(&[parent.into()], false).is_err());
        assert!(
            library
                .rename_folder(FavoriteFolderId::Bar, "Replacement")
                .is_err()
        );
        assert!(library.add_folder(FavoriteFolderId::Bar, "   ").is_err());
        assert_eq!(library.removal_count(&[child.into(), parent.into()])?, 3);
        let moved = library.move_items(
            &[item.into(), parent.into()],
            FavoriteFolderId::Other,
            Some(before.into()),
        )?;
        assert_eq!(moved.parent(item.into()), Some(child));
        assert_eq!(
            moved.folder(FavoriteFolderId::Other).unwrap().children,
            [parent.into(), before.into()]
        );
        assert_eq!(moved.list(None, "reviews / child")?.len(), 1);
        let sorted = moved.sort(FavoriteFolderId::Other)?;
        assert_eq!(
            sorted.folder(FavoriteFolderId::Other).unwrap().children,
            [before.into(), parent.into()]
        );
        let copied =
            sorted.copy_items(&[parent.into(), child.into()], FavoriteFolderId::Bar, None)?;
        assert_eq!(copied.matches(&NavigationAddress::Organizations).len(), 2);
        assert!(copied.copy_items(&[item.into()], child, None).is_err());
        Ok(())
    }

    #[test]
    fn favorites_reject_broken_references_future_versions_and_invalid_selections() -> Result<()> {
        let mut doc = FavoritesDocument::default();
        doc.version += 1;
        assert!(FavoritesLibrary::checked(doc).is_err());
        let mut doc = FavoritesDocument::default();
        doc.folders
            .get_mut(&FavoriteFolderId::Bar)
            .unwrap()
            .children
            .push(FavoriteFolderId::Other.into());
        assert!(FavoritesLibrary::checked(doc).is_err());
        let mut doc = FavoritesDocument::default();
        let id = FavoriteFolderId::new();
        doc.folders.insert(
            id,
            FavoriteFolder {
                name: "Cycle".into(),
                children: vec![id.into()],
            },
        );
        assert!(FavoritesLibrary::checked(doc).is_err());
        let mut doc = FavoritesDocument::default();
        doc.folders
            .get_mut(&FavoriteFolderId::Other)
            .unwrap()
            .children
            .push(FavoriteId::new().into());
        assert!(FavoritesLibrary::checked(doc).is_err());
        let mut address="ct az entra group selection --group-id 11111111-1111-4111-8111-111111111111 --tenant 22222222-2222-4222-8222-222222222222 --account 33333333-3333-4333-8333-333333333333 --auth-source browser".parse()?;
        if let NavigationAddress::Selection { group_ids, .. } = &mut address {
            group_ids.clear();
        }
        assert!(
            FavoritesLibrary::default()
                .add(FavoriteFolderId::Bar, "Empty", address)
                .is_err()
        );
        Ok(())
    }

    #[test]
    fn favorites_large_library_keeps_deep_folders_and_last_address_searchable() -> Result<()> {
        use crate::NotebookId;
        let mut document = FavoritesDocument::default();
        let mut parent = FavoriteFolderId::Other;
        for depth in 0..512 {
            let id = FavoriteFolderId::new();
            document
                .folders
                .get_mut(&parent)
                .unwrap()
                .children
                .push(id.into());
            document.folders.insert(
                id,
                FavoriteFolder {
                    name: format!("Folder {depth}"),
                    children: Vec::new(),
                },
            );
            parent = id;
        }
        let mut final_id = None;
        for n in 1..=10_000 {
            let id = FavoriteId::new();
            let folder = if n == 10_000 {
                parent
            } else {
                FavoriteFolderId::Bar
            };
            let notebook = NotebookId::new();
            document
                .folders
                .get_mut(&folder)
                .unwrap()
                .children
                .push(id.into());
            document.favorites.insert(
                id,
                Favorite {
                    name: format!("Review {n} – {}", "Synthetic ".repeat(8).trim_end()),
                    address: NavigationAddress::Notebook {
                        notebook,
                        view: None,
                    },
                },
            );
            final_id = Some((id, notebook));
        }
        let bytes = facet_json::to_string(&document)?.into_bytes();
        let library = FavoritesLibrary::decode(&bytes)?;
        assert_eq!(library.tree().len(), 10_514);
        let (id, notebook) = final_id.unwrap();
        let row = library.list(None, &notebook.to_string())?;
        assert_eq!(row.len(), 1);
        assert_eq!(row[0].id, id.into());
        assert!(row[0].path.ends_with("Folder 511"));
        assert_eq!(
            library
                .removal_count(&[library.folder(FavoriteFolderId::Other).unwrap().children[0]])?,
            513
        );
        Ok(())
    }
}
