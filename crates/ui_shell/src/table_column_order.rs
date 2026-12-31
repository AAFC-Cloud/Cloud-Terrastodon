use eframe::egui::Context;
use eframe::egui::Id;
use facet::Facet;
use std::collections::HashSet;

/// Persisted column ordering for tables (such as Logs views) that manage a
/// fixed set of named columns without full [`crate::reflected_table::ReflectedTable`]
/// visibility/presentation preferences.
#[derive(Clone, Debug, Default, PartialEq, Eq, Facet)]
pub struct TableColumnOrder {
    pub keys: Vec<String>,
}

impl TableColumnOrder {
    fn storage_id(table_id: Id) -> Id {
        Id::new(("table-column-order-v1", table_id))
    }

    fn cache_id(table_id: Id) -> Id {
        Id::new(("table-column-order-cache-v1", table_id))
    }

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
                        tracing::warn!(%error, "Cannot restore table column order");
                        None
                    }
                })
                .unwrap_or_default();
            data.insert_temp(cache_id, decoded.clone());
            decoded
        })
    }

    pub fn save(ctx: &Context, table_id: Id, state: &Self) {
        let storage_id = Self::storage_id(table_id);
        let cache_id = Self::cache_id(table_id);
        ctx.data_mut(|data| {
            data.insert_temp(cache_id, state.clone());
            match facet_json::to_string(state) {
                Ok(text) => data.insert_persisted(storage_id, text),
                Err(error) => {
                    tracing::warn!(%error, "Cannot save table column order");
                }
            }
        });
        ctx.request_repaint();
    }

    pub fn reset(ctx: &Context, table_id: Id) {
        let storage_id = Self::storage_id(table_id);
        let cache_id = Self::cache_id(table_id);
        ctx.data_mut(|data| {
            data.remove::<Self>(cache_id);
            data.remove::<String>(storage_id);
        });
        ctx.request_repaint();
    }

    /// Reconcile saved keys against `defaults`, preserving saved relative order,
    /// dropping unknown keys, and appending newly introduced keys in default order.
    #[must_use]
    pub fn reconcile(&self, defaults: &[&str]) -> Vec<String> {
        if self.keys.is_empty() {
            return defaults.iter().map(|key| (*key).to_owned()).collect();
        }
        let valid: HashSet<&str> = defaults.iter().copied().collect();
        let mut seen = HashSet::with_capacity(defaults.len());
        let mut resolved = Vec::with_capacity(defaults.len());
        for saved in &self.keys {
            if valid.contains(saved.as_str()) && seen.insert(saved.clone()) {
                resolved.push(saved.clone());
            }
        }
        for &fallback in defaults {
            if seen.insert(fallback.to_owned()) {
                resolved.push(fallback.to_owned());
            }
        }
        resolved
    }

    /// Move `source_key` immediately before or after `target_key`.
    /// Returns `true` when the order changed.
    pub fn reorder_key(
        keys: &mut Vec<String>,
        source_key: &str,
        target_key: &str,
        before: bool,
    ) -> bool {
        if source_key == target_key {
            return false;
        }
        let Some(from) = keys.iter().position(|key| key == source_key) else {
            return false;
        };
        let original = keys.clone();
        let item = keys.remove(from);
        if let Some(target_idx) = keys.iter().position(|key| key == target_key) {
            let insert_at = (target_idx + usize::from(!before)).min(keys.len());
            keys.insert(insert_at, item);
            *keys != original
        } else {
            keys.insert(from.min(keys.len()), item);
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reconcile_and_reorder_handle_all_positions_and_unknown_keys() {
        let defaults = ["time", "level", "target", "scopes", "message"];
        let saved = TableColumnOrder {
            keys: vec!["message".to_owned(), "stale".to_owned(), "level".to_owned()],
        };
        let mut order = saved.reconcile(&defaults);
        assert_eq!(order, ["message", "level", "time", "target", "scopes"]);

        assert!(TableColumnOrder::reorder_key(
            &mut order, "scopes", "message", true
        ));
        assert_eq!(order, ["scopes", "message", "level", "time", "target"]);

        assert!(TableColumnOrder::reorder_key(
            &mut order, "scopes", "target", false
        ));
        assert_eq!(order, ["message", "level", "time", "target", "scopes"]);

        // Reordering onto self or missing key is a safe no-op.
        assert!(!TableColumnOrder::reorder_key(
            &mut order, "time", "time", true
        ));
        assert!(!TableColumnOrder::reorder_key(
            &mut order, "missing", "time", true
        ));
        assert!(!TableColumnOrder::reorder_key(
            &mut order, "time", "missing", true
        ));
    }

    #[test]
    fn order_persists_across_cache_invalidation_and_reset() {
        let ctx = Context::default();
        let id = Id::new("logs-order-test");
        let custom = TableColumnOrder {
            keys: vec!["message".to_owned(), "time".to_owned()],
        };
        TableColumnOrder::save(&ctx, id, &custom);
        ctx.data_mut(|data| data.remove::<TableColumnOrder>(TableColumnOrder::cache_id(id)));
        assert_eq!(TableColumnOrder::load(&ctx, id), custom);

        TableColumnOrder::reset(&ctx, id);
        assert_eq!(
            TableColumnOrder::load(&ctx, id),
            TableColumnOrder::default()
        );
    }
}
