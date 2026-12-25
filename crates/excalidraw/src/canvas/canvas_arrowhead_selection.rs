use super::CanvasDocument;
use super::CanvasElementKind;
use super::CanvasPathEnd;
use crate::ExcalidrawArrowhead;
use crate::interactive_scene_fields::deleted;
use std::collections::HashSet;

/// A plain end is an editable choice. An unsupported marker in a file
/// is distinct from an explicit plain end and from a mixed selection.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CanvasArrowheadSelection {
    Uniform(Option<ExcalidrawArrowhead>),
    Other,
    Mixed,
}

impl CanvasDocument {
    /// The two ends are independent. Two arrows with different tips can
    /// still have identical tails. Hide this control for non-arrow selections.
    pub fn selected_arrowheads(&self) -> Option<[CanvasArrowheadSelection; 2]> {
        use CanvasArrowheadSelection::*;
        let selected = self.selection.iter().collect::<HashSet<_>>();
        let mut pair = None;
        for (fields, item) in self
            .scene()
            .elements
            .iter()
            .filter(|f| !deleted(f))
            .zip(&self.drawing().elements)
        {
            if !selected.contains(&item.id) {
                continue;
            }
            if item.kind != CanvasElementKind::Arrow {
                return None;
            }
            let ends = [CanvasPathEnd::Start, CanvasPathEnd::End].map(|at| {
                if at.unrecognized(item, fields) {
                    Other
                } else {
                    Uniform(at.marker(item))
                }
            });
            for (state, next) in pair.get_or_insert(ends).iter_mut().zip(ends) {
                if *state != next {
                    *state = Mixed;
                }
            }
        }
        pair
    }
}
