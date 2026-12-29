use crate::reflected_table_tree::ReflectedTableTree;
use crate::reflected_table_tree_node::ReflectedTableTreeNode;
use eframe::egui::Context;
use eframe::egui::Id;
use facet::Facet;
use std::collections::HashSet;

/// Persisted node expansion state for a hierarchical [`crate::reflected_table::ReflectedTable`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Facet)]
pub struct ReflectedTableTreeState {
    /// Whether `initially_expanded_layers` has already been applied to this table.
    #[facet(default)]
    pub initialized: bool,
    /// Persisted keys of expanded parent nodes.
    #[facet(default)]
    pub expanded: HashSet<String>,
}

impl ReflectedTableTreeState {
    fn storage_id(table_id: Id) -> Id {
        Id::new(("reflected-table-tree-v1", table_id))
    }

    fn cache_id(table_id: Id) -> Id {
        Id::new(("reflected-table-tree-cache-v1", table_id))
    }

    /// Load persisted expansion state for `table_id`, cached in egui temp memory.
    #[must_use]
    pub fn load(ctx: &Context, table_id: Id) -> Self {
        let storage_id = Self::storage_id(table_id);
        let cache_id = Self::cache_id(table_id);
        ctx.data_mut(|data| {
            if let Some(cached) = data.get_temp::<Self>(cache_id) {
                return cached;
            }
            let decoded = data
                .get_persisted::<String>(storage_id)
                .and_then(|text| match facet_json::from_str::<Self>(&text) {
                    Ok(state) => Some(state),
                    Err(error) => {
                        tracing::warn!(%error, "Cannot restore reflected table tree state");
                        None
                    }
                })
                .unwrap_or_default();
            data.insert_temp(cache_id, decoded.clone());
            decoded
        })
    }

    /// Persist tree expansion state so expanded branches survive restarts.
    pub fn save(ctx: &Context, table_id: Id, state: &Self) {
        let storage_id = Self::storage_id(table_id);
        let cache_id = Self::cache_id(table_id);
        ctx.data_mut(|data| {
            data.insert_temp(cache_id, state.clone());
            match facet_json::to_string(state) {
                Ok(text) => data.insert_persisted(storage_id, text),
                Err(error) => {
                    tracing::warn!(%error, "Cannot save reflected table tree state");
                }
            }
        });
        ctx.request_repaint();
    }

    /// Clear persisted tree expansion state for `table_id`.
    pub fn reset(ctx: &Context, table_id: Id) {
        let storage_id = Self::storage_id(table_id);
        let cache_id = Self::cache_id(table_id);
        ctx.data_mut(|data| {
            data.remove::<Self>(cache_id);
            data.remove::<String>(storage_id);
        });
        ctx.request_repaint();
    }

    /// Apply `initially_expanded_layers` once when no saved tree state has been seeded yet.
    ///
    /// Returns `true` when this call modified state and should be persisted.
    pub fn seed_initial_layers(&mut self, tree: &ReflectedTableTree, layers: usize) -> bool {
        if self.initialized || tree.is_empty() {
            return false;
        }
        self.initialized = true;
        if layers > 0 {
            self.expanded.extend(tree.expandable_keys_within(layers));
        }
        true
    }

    /// Toggle expansion for a single node key, returning the new expanded state.
    pub fn toggle(&mut self, key: &str) -> bool {
        self.initialized = true;
        if self.expanded.remove(key) {
            false
        } else {
            self.expanded.insert(key.to_owned());
            true
        }
    }

    /// Whether at least one visible parent node is currently collapsed.
    #[must_use]
    pub fn can_expand_one_layer(&self, visible: &[ReflectedTableTreeNode]) -> bool {
        visible
            .iter()
            .any(|node| node.has_children && !self.expanded.contains(&node.key))
    }

    /// Whether at least one visible parent node is currently expanded.
    #[must_use]
    pub fn can_collapse_one_layer(&self, visible: &[ReflectedTableTreeNode]) -> bool {
        visible
            .iter()
            .any(|node| node.has_children && self.expanded.contains(&node.key))
    }

    /// Expand the shallowest visible layer that still has collapsed parent nodes.
    ///
    /// Returns `true` when at least one node was expanded.
    pub fn expand_one_layer(&mut self, tree: &ReflectedTableTree) -> bool {
        let visible = tree.visible(&self.expanded, false);
        let Some(shallowest_closed) = visible
            .iter()
            .filter(|node| node.has_children && !self.expanded.contains(&node.key))
            .map(|node| node.depth)
            .min()
        else {
            return false;
        };
        self.initialized = true;
        let mut changed = false;
        for node in visible {
            if node.has_children && node.depth == shallowest_closed {
                changed |= self.expanded.insert(node.key);
            }
        }
        changed
    }

    /// Collapse the deepest visible layer that still has expanded parent nodes.
    ///
    /// Returns `true` when at least one node was collapsed.
    pub fn collapse_one_layer(&mut self, tree: &ReflectedTableTree) -> bool {
        let visible = tree.visible(&self.expanded, false);
        let Some(deepest_open) = visible
            .iter()
            .filter(|node| node.has_children && self.expanded.contains(&node.key))
            .map(|node| node.depth)
            .max()
        else {
            return false;
        };
        self.initialized = true;
        let mut changed = false;
        for node in visible {
            if node.has_children && node.depth == deepest_open {
                changed |= self.expanded.remove(&node.key);
            }
        }
        changed
    }
}
