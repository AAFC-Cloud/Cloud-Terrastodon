use crate::reflected_table_sort::ReflectedTableSort;
use crate::reflected_table_tree_entry::ReflectedTableTreeEntry;
use crate::reflected_table_tree_node::ReflectedTableTreeNode;
use std::cmp::Ordering;
use std::collections::HashMap;
use std::collections::HashSet;

/// Cycle-broken, per-parent sorted hierarchical forest for
/// [`crate::reflected_table::ReflectedTable`].
#[derive(Clone, Debug)]
pub struct ReflectedTableTree {
    entries: Vec<ReflectedTableTreeEntry>,
    children: HashMap<Option<String>, Vec<usize>>,
    matched_keys: HashSet<String>,
}

impl ReflectedTableTree {
    /// Build a filtered, cycle-broken tree whose siblings share one sort order.
    ///
    /// Primary rows should appear before extra ancestor rows in `entries` so that when a
    /// key exists in both sets, the primary row's metadata and match status win.
    #[must_use]
    pub fn build(
        entries: Vec<ReflectedTableTreeEntry>,
        sort: ReflectedTableSort,
        folders_first: bool,
    ) -> Self {
        let mut lookup: HashMap<String, usize> = HashMap::with_capacity(entries.len());
        let mut matched_keys = HashSet::new();
        for (idx, entry) in entries.iter().enumerate() {
            lookup.entry(entry.key.clone()).or_insert(idx);
            if entry.matched {
                matched_keys.insert(entry.key.clone());
            }
        }

        let mut parents: HashMap<String, Option<String>> = HashMap::new();
        for entry in entries.iter().filter(|entry| entry.matched) {
            let mut path = HashSet::new();
            let mut current_key = entry.key.clone();
            loop {
                if !path.insert(current_key.clone()) {
                    // Break snapshot or data cycles cleanly by detaching this node as a root.
                    parents.insert(current_key, None);
                    break;
                }
                if parents.contains_key(&current_key) {
                    break;
                }
                let Some(&current_idx) = lookup.get(&current_key) else {
                    break;
                };
                let resolved_parent = entries[current_idx]
                    .parent_key
                    .as_ref()
                    .filter(|parent| {
                        *parent != &current_key && lookup.contains_key(parent.as_str())
                    })
                    .cloned();
                parents.insert(current_key.clone(), resolved_parent.clone());
                let Some(next_key) = resolved_parent else {
                    break;
                };
                current_key = next_key;
            }
        }

        let mut children: HashMap<Option<String>, Vec<usize>> = HashMap::new();
        for (key, parent) in parents {
            if let Some(&entry_idx) = lookup.get(&key) {
                children.entry(parent).or_default().push(entry_idx);
            }
        }

        let sorted = sort.column != usize::MAX;
        for siblings in children.values_mut() {
            siblings.sort_by(|&a_idx, &b_idx| {
                let a = &entries[a_idx];
                let b = &entries[b_idx];
                if folders_first {
                    match b.is_group.cmp(&a.is_group) {
                        Ordering::Equal => {}
                        ord => return ord,
                    }
                }
                if !sorted {
                    return a_idx.cmp(&b_idx);
                }
                let ord = a
                    .sort_key
                    .cmp(&b.sort_key)
                    .then_with(|| a.arrival_ordinal.cmp(&b.arrival_ordinal))
                    .then_with(|| a.id.value().cmp(&b.id.value()))
                    .then_with(|| a_idx.cmp(&b_idx));
                if sort.descending { ord.reverse() } else { ord }
            });
        }

        Self {
            entries,
            children,
            matched_keys,
        }
    }

    /// Number of primary rows that matched search and filters (excluding context-only ancestors).
    #[must_use]
    pub fn matching_count(&self) -> usize {
        self.matched_keys.len()
    }

    /// Whether the built forest has no visible root rows.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.children.get(&None).is_none_or(Vec::is_empty)
    }

    /// Collect keys of all parent nodes at depth `< layers` for initial expansion seeding.
    #[must_use]
    pub fn expandable_keys_within(&self, layers: usize) -> HashSet<String> {
        let mut keys = HashSet::new();
        if layers == 0 {
            return keys;
        }
        let mut stack: Vec<(usize, usize)> = self
            .children
            .get(&None)
            .into_iter()
            .flatten()
            .rev()
            .map(|&idx| (idx, 0))
            .collect();
        let mut visited = HashSet::new();
        while let Some((entry_idx, depth)) = stack.pop() {
            let entry = &self.entries[entry_idx];
            if !visited.insert(entry.key.as_str()) {
                continue;
            }
            if let Some(child_indices) = self.children.get(&Some(entry.key.clone()))
                && !child_indices.is_empty()
                && depth < layers
            {
                keys.insert(entry.key.clone());
                stack.extend(child_indices.iter().rev().map(|&idx| (idx, depth + 1)));
            }
        }
        keys
    }

    /// Flatten visible rows in depth-first pre-order, respecting `expanded` unless
    /// `reveal_matches` is `true` (used during active search/filter without mutating
    /// persisted expansion state).
    #[must_use]
    pub fn visible(
        &self,
        expanded: &HashSet<String>,
        reveal_matches: bool,
    ) -> Vec<ReflectedTableTreeNode> {
        let Some(roots) = self.children.get(&None) else {
            return Vec::new();
        };
        let root_count = roots.len();
        let mut stack: Vec<(usize, usize, Vec<bool>, bool)> = roots
            .iter()
            .enumerate()
            .rev()
            .map(|(pos, &idx)| (idx, 0, Vec::new(), pos + 1 == root_count))
            .collect();
        let mut visited = HashSet::new();
        let mut nodes = Vec::new();
        while let Some((entry_idx, depth, ancestor_continuations, is_last_sibling)) = stack.pop() {
            let entry = &self.entries[entry_idx];
            if !visited.insert(entry.key.as_str()) {
                continue;
            }
            let child_indices = self
                .children
                .get(&Some(entry.key.clone()))
                .filter(|children| !children.is_empty());
            let has_children = child_indices.is_some();
            let is_context = !self.matched_keys.contains(&entry.key);
            nodes.push(ReflectedTableTreeNode {
                row_index: entry.row_index,
                key: entry.key.clone(),
                id: entry.id,
                depth,
                has_children,
                is_context,
                is_group: entry.is_group,
                ancestor_continuations: ancestor_continuations.clone(),
                is_last_sibling,
            });
            if let Some(children) = child_indices
                && (reveal_matches || expanded.contains(&entry.key))
            {
                let mut child_continuations = ancestor_continuations;
                if depth > 0 {
                    child_continuations.push(!is_last_sibling);
                }
                let child_count = children.len();
                for (pos, &child_idx) in children.iter().enumerate().rev() {
                    stack.push((
                        child_idx,
                        depth + 1,
                        child_continuations.clone(),
                        pos + 1 == child_count,
                    ));
                }
            }
        }
        nodes
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reflected_table_tree_state::ReflectedTableTreeState;
    use eframe::egui::Id;

    fn entry(
        row_index: usize,
        key: &str,
        parent: Option<&str>,
        label: &str,
        is_group: bool,
        matched: bool,
    ) -> ReflectedTableTreeEntry {
        ReflectedTableTreeEntry {
            row_index,
            id: Id::new(key),
            key: key.to_owned(),
            parent_key: parent.map(str::to_owned),
            is_group,
            matched,
            sort_key: Some((None, label.to_lowercase())),
            arrival_ordinal: None,
        }
    }

    #[test]
    fn sibling_sort_keeps_folders_first_in_both_directions() {
        let entries = vec![
            entry(0, "root", None, "Root", true, true),
            entry(1, "file-a", Some("root"), "alpha.rs", false, true),
            entry(2, "dir-z", Some("root"), "z_dir", true, true),
            entry(3, "file-z", Some("root"), "zulu.rs", false, true),
            entry(4, "dir-a", Some("root"), "a_dir", true, true),
        ];
        let expanded = HashSet::from(["root".to_owned()]);

        let asc = ReflectedTableTree::build(entries.clone(), ReflectedTableSort::INITIAL, true);
        assert_eq!(
            asc.visible(&expanded, false)
                .into_iter()
                .map(|n| n.key)
                .collect::<Vec<_>>(),
            ["root", "dir-a", "dir-z", "file-a", "file-z"]
        );

        let desc = ReflectedTableTree::build(
            entries,
            ReflectedTableSort {
                column: 0,
                descending: true,
                from_right: false,
            },
            true,
        );
        assert_eq!(
            desc.visible(&expanded, false)
                .into_iter()
                .map(|n| n.key)
                .collect::<Vec<_>>(),
            ["root", "dir-z", "dir-a", "file-z", "file-a"]
        );
    }

    #[test]
    fn cycle_breaking_detaches_loops_and_keeps_orphans_visible_as_roots() {
        let entries = vec![
            entry(0, "self", Some("self"), "Self cycle", false, true),
            entry(1, "a", Some("b"), "Alpha", false, true),
            entry(2, "b", Some("a"), "Beta", false, true),
            entry(3, "orphan", Some("missing"), "Orphan", false, true),
            entry(4, "tail", Some("cyc1"), "Tail", false, true),
            entry(5, "cyc1", Some("cyc2"), "Cycle 1", false, false),
            entry(6, "cyc2", Some("cyc1"), "Cycle 2", false, false),
        ];
        let tree = ReflectedTableTree::build(entries, ReflectedTableSort::INITIAL, false);
        let visible = tree.visible(&HashSet::new(), true);
        let keys: HashSet<_> = visible.iter().map(|n| n.key.as_str()).collect();
        for expected in ["self", "a", "b", "orphan", "tail", "cyc1", "cyc2"] {
            assert!(keys.contains(expected), "missing {expected} in {keys:?}");
        }
        assert!(visible.iter().any(|n| n.key == "self" && n.depth == 0));
        assert!(visible.iter().any(|n| n.key == "orphan" && n.depth == 0));
    }

    #[test]
    fn search_retains_muted_ancestors_without_mutating_saved_expanded_state() {
        let entries = vec![
            entry(0, "epic", None, "Epic", true, false),
            entry(1, "feature", Some("epic"), "Feature", true, false),
            entry(2, "hit-z", Some("feature"), "Needle Z", false, true),
            entry(3, "hit-a", Some("feature"), "Needle A", false, true),
            entry(4, "other", Some("feature"), "Unrelated", false, false),
        ];
        let tree = ReflectedTableTree::build(
            entries,
            ReflectedTableSort {
                column: 0,
                descending: true,
                from_right: false,
            },
            false,
        );
        assert_eq!(tree.matching_count(), 2);

        let saved_expanded = HashSet::new();
        // Without reveal_matches, only the root context row is visible.
        assert_eq!(tree.visible(&saved_expanded, false).len(), 1);

        // With reveal_matches, the entire matching branch is revealed while saved_expanded stays empty.
        let revealed = tree.visible(&saved_expanded, true);
        assert!(saved_expanded.is_empty());
        assert_eq!(
            revealed
                .iter()
                .map(|n| (n.key.as_str(), n.depth, n.is_context, n.is_last_sibling))
                .collect::<Vec<_>>(),
            [
                ("epic", 0, true, true),
                ("feature", 1, true, true),
                ("hit-z", 2, false, false),
                ("hit-a", 2, false, true),
            ]
        );
        // Feature is the last child of Epic so depth-2 leaves have continuation=false at column 0.
        assert_eq!(revealed[2].ancestor_continuations, vec![false]);
        assert_eq!(revealed[3].ancestor_continuations, vec![false]);
    }

    #[test]
    fn expand_and_collapse_one_layer_step_level_by_level_with_guide_continuations() {
        let entries = vec![
            entry(0, "r1", None, "Root 1", true, true),
            entry(1, "f1", Some("r1"), "Folder 1", true, true),
            entry(2, "l1", Some("f1"), "Leaf 1", false, true),
            entry(3, "f2", Some("r1"), "Folder 2", true, true),
            entry(4, "l2", Some("f2"), "Leaf 2", false, true),
        ];
        let tree = ReflectedTableTree::build(entries, ReflectedTableSort::INITIAL, false);
        let mut state = ReflectedTableTreeState::default();

        // Layer 0 only: Root 1 collapsed.
        assert_eq!(
            tree.visible(&state.expanded, false)
                .iter()
                .map(|n| n.key.as_str())
                .collect::<Vec<_>>(),
            ["r1"]
        );

        // Expand layer 0 -> reveals f1, f2.
        assert!(state.expand_one_layer(&tree));
        assert_eq!(
            tree.visible(&state.expanded, false)
                .iter()
                .map(|n| n.key.as_str())
                .collect::<Vec<_>>(),
            ["r1", "f1", "f2"]
        );

        // Expand layer 1 -> reveals l1 and l2.
        assert!(state.expand_one_layer(&tree));
        let all = tree.visible(&state.expanded, false);
        assert_eq!(
            all.iter().map(|n| n.key.as_str()).collect::<Vec<_>>(),
            ["r1", "f1", "l1", "f2", "l2"]
        );
        // f1 is NOT last sibling under r1, so l1 draws a continuation vertical bar at column 0.
        assert_eq!(all[2].ancestor_continuations, vec![true]);
        assert!(all[2].is_last_sibling);
        // f2 IS last sibling under r1, so l2 has no vertical bar at column 0.
        assert_eq!(all[4].ancestor_continuations, vec![false]);
        assert!(all[4].is_last_sibling);

        // No deeper closed layer remains.
        assert!(!state.expand_one_layer(&tree));

        // Collapse deepest open layer (depth 1: f1 & f2) -> leaves r1, f1, f2.
        assert!(state.collapse_one_layer(&tree));
        assert_eq!(
            tree.visible(&state.expanded, false)
                .iter()
                .map(|n| n.key.as_str())
                .collect::<Vec<_>>(),
            ["r1", "f1", "f2"]
        );

        // Collapse next layer (depth 0: r1) -> leaves r1 only.
        assert!(state.collapse_one_layer(&tree));
        assert_eq!(
            tree.visible(&state.expanded, false)
                .iter()
                .map(|n| n.key.as_str())
                .collect::<Vec<_>>(),
            ["r1"]
        );
        assert!(!state.collapse_one_layer(&tree));
    }

    #[test]
    fn seed_initial_layers_expands_requested_depth_once() {
        let entries = vec![
            entry(0, "r1", None, "Root", true, true),
            entry(1, "f1", Some("r1"), "Folder", true, true),
            entry(2, "l1", Some("f1"), "Leaf", false, true),
        ];
        let tree = ReflectedTableTree::build(entries, ReflectedTableSort::INITIAL, false);
        let mut state = ReflectedTableTreeState::default();
        assert!(state.seed_initial_layers(&tree, 1));
        assert_eq!(state.expanded, HashSet::from(["r1".to_owned()]));
        // Subsequent calls do not override user collapses.
        state.toggle("r1");
        assert!(!state.seed_initial_layers(&tree, 1));
        assert!(state.expanded.is_empty());
    }
}
