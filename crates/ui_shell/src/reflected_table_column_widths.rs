use eframe::egui::Context;
use eframe::egui::Id;
use facet::Facet;
use std::collections::BTreeMap;

/// Persisted per-column widths (keyed by stable column key) for tables that
/// support zero-width collapsing and Excel-style leftward cascade resizing.
#[derive(Clone, Debug, Default, PartialEq, Facet)]
pub struct ReflectedTableColumnWidths {
    pub widths: BTreeMap<String, f32>,
}

impl ReflectedTableColumnWidths {
    /// Widths strictly below this threshold snap to `0.0` (collapsed).
    pub const COLLAPSED_EPSILON: f32 = 0.5;

    fn storage_id(table_id: Id) -> Id {
        Id::new(("reflected-table-column-widths-v1", table_id))
    }

    fn cache_id(table_id: Id) -> Id {
        Id::new(("reflected-table-column-widths-cache-v1", table_id))
    }

    #[must_use]
    pub fn is_collapsed(width: f32) -> bool {
        !width.is_finite() || width < Self::COLLAPSED_EPSILON
    }

    #[must_use]
    pub fn normalize(width: f32) -> f32 {
        if Self::is_collapsed(width) {
            0.0
        } else {
            width
        }
    }

    /// Load persisted column widths for `table_id`, cached in egui temp memory.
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
                        tracing::warn!(%error, "Cannot restore table column widths");
                        None
                    }
                })
                .unwrap_or_default();
            data.insert_temp(cache_id, decoded.clone());
            decoded
        })
    }

    /// Persist column widths so custom sizes and collapsed columns survive restarts.
    pub fn save(ctx: &Context, table_id: Id, state: &Self) {
        let storage_id = Self::storage_id(table_id);
        let cache_id = Self::cache_id(table_id);
        ctx.data_mut(|data| {
            data.insert_temp(cache_id, state.clone());
            match facet_json::to_string(state) {
                Ok(text) => data.insert_persisted(storage_id, text),
                Err(error) => {
                    tracing::warn!(%error, "Cannot save table column widths");
                }
            }
        });
        ctx.request_repaint();
    }

    /// Clear all custom width overrides so columns return to their default widths.
    pub fn reset(ctx: &Context, table_id: Id) {
        let storage_id = Self::storage_id(table_id);
        let cache_id = Self::cache_id(table_id);
        ctx.data_mut(|data| {
            data.remove::<Self>(cache_id);
            data.remove::<String>(storage_id);
        });
        ctx.request_repaint();
    }

    #[must_use]
    pub fn has_overrides(&self) -> bool {
        !self.widths.is_empty()
    }

    #[must_use]
    pub fn is_key_collapsed(&self, key: &str) -> bool {
        self.widths
            .get(key)
            .copied()
            .is_some_and(Self::is_collapsed)
    }

    /// Restore `key` back to its default width by removing any persisted override.
    pub fn restore_key(&mut self, key: &str) -> bool {
        self.widths.remove(key).is_some()
    }

    /// Apply an Excel-style resize delta at `boundary_index` relative to `initial_widths`.
    ///
    /// - Positive `delta_x` widens `widths[boundary_index]` (including expanding a
    ///   collapsed `0.0`-width column smoothly rightward).
    /// - Negative `delta_x` shrinks `widths[boundary_index]` all the way down to `0.0`,
    ///   then cascades any leftover leftward movement into `boundary_index - 1`,
    ///   `boundary_index - 2`, ..., down to `0`, collapsing multiple preceding columns
    ///   in one continuous drag gesture.
    #[must_use]
    pub fn apply_cascade_resize(
        initial_widths: &[f32],
        boundary_index: usize,
        delta_x: f32,
    ) -> Vec<f32> {
        let mut widths: Vec<f32> = initial_widths
            .iter()
            .copied()
            .map(Self::normalize)
            .collect();
        if boundary_index >= widths.len() || !delta_x.is_finite() {
            return widths;
        }
        if delta_x >= 0.0 {
            widths[boundary_index] = Self::normalize(widths[boundary_index] + delta_x);
            return widths;
        }
        let mut remaining = -delta_x;
        for index in (0..=boundary_index).rev() {
            if remaining <= 0.0 {
                break;
            }
            let available = widths[index];
            let shrink = available.min(remaining);
            widths[index] = Self::normalize(available - shrink);
            remaining -= shrink;
        }
        widths
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shrink_single_column_to_zero_without_floor() {
        let initial = [120.0, 90.0, 140.0];
        assert_eq!(
            ReflectedTableColumnWidths::apply_cascade_resize(&initial, 1, -40.0),
            vec![120.0, 50.0, 140.0]
        );
        assert_eq!(
            ReflectedTableColumnWidths::apply_cascade_resize(&initial, 1, -90.0),
            vec![120.0, 0.0, 140.0]
        );
    }

    #[test]
    fn leftward_drag_cascades_across_three_columns_and_reverses_cleanly() {
        let initial = [100.0, 80.0, 60.0, 150.0];
        // Collapse column 2 completely and eat 30px into column 1.
        assert_eq!(
            ReflectedTableColumnWidths::apply_cascade_resize(&initial, 2, -90.0),
            vec![100.0, 50.0, 0.0, 150.0]
        );
        // Collapse columns 2, 1, and half of column 0 in one drag.
        assert_eq!(
            ReflectedTableColumnWidths::apply_cascade_resize(&initial, 2, -190.0),
            vec![50.0, 0.0, 0.0, 150.0]
        );
        // Collapse all three preceding columns down to 0.0 and clamp cleanly past the edge.
        assert_eq!(
            ReflectedTableColumnWidths::apply_cascade_resize(&initial, 2, -400.0),
            vec![0.0, 0.0, 0.0, 150.0]
        );
        // Reversing rightward mid-drag computes from the same initial snapshot smoothly.
        assert_eq!(
            ReflectedTableColumnWidths::apply_cascade_resize(&initial, 2, -20.0),
            vec![100.0, 80.0, 40.0, 150.0]
        );
    }

    #[test]
    fn collapsed_column_expands_rightward_from_zero() {
        let collapsed = [100.0, 0.0, 0.0, 150.0];
        assert_eq!(
            ReflectedTableColumnWidths::apply_cascade_resize(&collapsed, 2, 75.0),
            vec![100.0, 0.0, 75.0, 150.0]
        );
        // Dragging further left from an already collapsed boundary cascades into column 0.
        assert_eq!(
            ReflectedTableColumnWidths::apply_cascade_resize(&collapsed, 2, -45.0),
            vec![55.0, 0.0, 0.0, 150.0]
        );
    }

    #[test]
    fn widths_persist_across_temp_cache_invalidation_and_reset() {
        let ctx = Context::default();
        let table_id = Id::new("persisted-widths-test");
        let mut widths = ReflectedTableColumnWidths::default();
        widths.widths.insert("level".to_owned(), 0.0);
        widths.widths.insert("message".to_owned(), 320.0);
        ReflectedTableColumnWidths::save(&ctx, table_id, &widths);

        ctx.data_mut(|data| {
            data.remove::<ReflectedTableColumnWidths>(ReflectedTableColumnWidths::cache_id(
                table_id,
            ));
        });
        let restored = ReflectedTableColumnWidths::load(&ctx, table_id);
        assert_eq!(restored, widths);
        assert!(restored.is_key_collapsed("level"));
        assert!(!restored.is_key_collapsed("message"));

        ReflectedTableColumnWidths::reset(&ctx, table_id);
        assert!(!ReflectedTableColumnWidths::load(&ctx, table_id).has_overrides());
    }
}
