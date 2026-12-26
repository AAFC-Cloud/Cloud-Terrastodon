use super::canvas_crop_drag::CanvasCropDrag;
use super::canvas_resize_handle::CanvasResizeHandle;
use cloud_terrastodon_excalidraw::CanvasBranchCount;
use cloud_terrastodon_excalidraw::CanvasBranchDirection;
use cloud_terrastodon_excalidraw::CanvasDocument;
use cloud_terrastodon_excalidraw::CanvasElement;
use cloud_terrastodon_excalidraw::CanvasElementKind;
use cloud_terrastodon_excalidraw::CanvasRect;
use cloud_terrastodon_excalidraw::CanvasViewport;
use cloud_terrastodon_excalidraw::ExcalidrawElementId;
use eframe::egui::PointerButton;
use eframe::egui::Pos2;
use std::collections::HashSet;

pub(super) enum CanvasGesture {
    Branch {
        direction: CanvasBranchDirection,
        count: CanvasBranchCount,
        preview: Box<CanvasDocument>,
    },
    Pan {
        button: PointerButton,
        origin: Pos2,
        view: CanvasViewport,
    },
    Draw {
        kind: CanvasElementKind,
        start: [f64; 2],
        end: [f64; 2],
        centered: bool,
    },
    Text {
        at: [f64; 2],
        free: bool,
    },
    Pencil(Vec<[f64; 2]>),
    Box {
        start: [f64; 2],
        end: [f64; 2],
        extend: bool,
    },
    Move {
        start: [f64; 2],
        delta: [f64; 2],
        target: ExcalidrawElementId,
        copy: bool,
        integer: bool,
        // The selection stays fixed until release. Index it once, including
        // the owners that carry connected routes along with them.
        targets: HashSet<ExcalidrawElementId>,
        bounds: Option<CanvasRect>,
    },
    Crop(Box<CanvasCropDrag>),
    Resize {
        origin: Pos2,
        handle: CanvasResizeHandle,
        bounds: CanvasRect,
    },
    Bend {
        index: usize,
        origin: Pos2,
        at: Option<[f64; 2]>,
    },
    Vertex {
        index: usize,
        origin: Pos2,
        at: Option<[f64; 2]>,
        bind: bool,
    },
    Erase(Vec<ExcalidrawElementId>),
}

impl CanvasGesture {
    /// Keep the minimum size symmetric when the drag starts at the center.
    pub(super) fn shape_bounds(start: [f64; 2], end: [f64; 2], centered: bool) -> CanvasRect {
        let mut rect = CanvasRect::between(start, end);
        if centered {
            rect.width *= 2.;
            rect.height *= 2.;
        }
        rect.width = rect.width.max(1.);
        rect.height = rect.height.max(1.);
        if centered {
            rect.x = start[0] - rect.width * 0.5;
            rect.y = start[1] - rect.height * 0.5;
        }
        rect
    }

    pub fn button(&self) -> PointerButton {
        match self {
            Self::Pan { button, .. } => *button,
            _ => PointerButton::Primary,
        }
    }

    /// Project a drag directly into the painter. Only its release rewrites
    /// the editable record and creates a durable revision.
    pub fn preview(&self, doc: &CanvasDocument, item: &CanvasElement) -> Option<CanvasElement> {
        if item.locked {
            return None;
        }
        let mut preview = self.project(doc, item)?;
        if let Err(error) = preview.layout_preview(item) {
            tracing::warn!(%error, element = %item.id.0, "Could not lay out a canvas drag preview");
            return None;
        }
        Some(preview)
    }

    fn project(&self, doc: &CanvasDocument, item: &CanvasElement) -> Option<CanvasElement> {
        if matches!(
            self,
            Self::Pan { .. }
                | Self::Branch { .. }
                | Self::Box { .. }
                | Self::Draw { .. }
                | Self::Pencil(_)
                | Self::Text { .. }
        ) {
            return None;
        }
        if let Some(label) = &item.label {
            let owner = doc.drawing().element(&label.container_id)?;
            let preview = self.preview(doc, owner)?;
            let mut text = item.follow_container(owner, &preview).ok()?;
            if matches!(self, Self::Erase(_)) {
                text.opacity = preview.opacity;
            }
            return Some(text);
        }
        if let Self::Erase(ids) = self {
            return ids.contains(&item.id).then(|| CanvasElement {
                opacity: 0.18,
                ..item.clone()
            });
        }
        let moving = matches!(self, Self::Move { copy: false, .. });
        let selected = |id: &ExcalidrawElementId| match self {
            Self::Move { targets, .. } => targets.contains(id),
            _ => doc.selection.contains(id),
        };
        let carried = moving && item.carries_route(selected);
        if !selected(&item.id) && !carried || item.json_edge && moving {
            if item.kind != CanvasElementKind::Arrow {
                return None;
            }
            return doc.drawing().follow_targets(item, |target, bounds| {
                if !selected(target) {
                    return None;
                }
                match self {
                    Self::Move {
                        delta, copy: false, ..
                    } => Some(bounds.translated(*delta)),
                    Self::Crop(drag) => drag.preview.as_ref().map(|(_, frame)| frame.bounds()),
                    Self::Resize { bounds, .. } => Some(*bounds),
                    _ => None,
                }
            });
        }
        match self {
            Self::Move { delta, .. } => {
                let mut preview = item.clone();
                preview.bounds = preview.bounds.translated(*delta);
                for point in &mut preview.points {
                    point[0] += delta[0];
                    point[1] += delta[1];
                }
                Some(preview)
            }
            Self::Crop(drag) => drag.preview.as_ref().map(|(_, frame)| frame.preview(item)),
            Self::Resize { bounds, .. } => Some(CanvasElement {
                bounds: *bounds,
                ..item.clone()
            }),
            Self::Bend {
                index,
                at: Some(at),
                ..
            } => item.with_bend(*index, *at).ok(),
            Self::Vertex {
                index,
                at: Some(at),
                bind,
                ..
            } => {
                let mut preview = item.clone();
                *preview.points.get_mut(*index)? = *at;
                if item.kind == CanvasElementKind::Arrow
                    && !item.json_edge
                    && (*index == 0 || *index + 1 == preview.points.len())
                {
                    let side = usize::from(*index != 0);
                    preview.bindings[side] = if *bind {
                        doc.drawing().snap_arrow(
                            &mut preview.points,
                            doc.viewport.zoom,
                            Some(*index),
                        )[side]
                            .take()
                    } else {
                        None
                    };
                }
                preview.bounds = CanvasRect::enclosing(&preview.points)?;
                Some(preview)
            }
            _ => None,
        }
    }
}
