use cloud_terrastodon_excalidraw::CanvasDocument;
use cloud_terrastodon_excalidraw::CanvasElement;
use cloud_terrastodon_excalidraw::CanvasElementKind;
use cloud_terrastodon_excalidraw::CanvasRect;
use cloud_terrastodon_excalidraw::CanvasViewport;
use cloud_terrastodon_excalidraw::ExcalidrawElementId;
use eframe::egui::Pos2;

pub(super) enum CanvasGesture {
    Pan {
        origin: Pos2,
        view: CanvasViewport,
    },
    Draw {
        kind: CanvasElementKind,
        start: [f64; 2],
        end: [f64; 2],
    },
    Pencil(Vec<[f64; 2]>),
    Box {
        start: [f64; 2],
        end: [f64; 2],
        initial: Vec<ExcalidrawElementId>,
    },
    Move {
        start: [f64; 2],
        delta: [f64; 2],
        copy: bool,
    },
    Resize {
        fixed: [f64; 2],
        corner: [f64; 2],
    },
    Vertex {
        index: usize,
        at: [f64; 2],
    },
    Erase(Vec<ExcalidrawElementId>),
}

impl CanvasGesture {
    /// Project a drag directly into the painter. Only its release rewrites
    /// the editable record and creates a durable revision.
    pub fn preview(&self, doc: &CanvasDocument, item: &CanvasElement) -> Option<CanvasElement> {
        if let Self::Erase(ids) = self {
            return ids.contains(&item.id).then(|| CanvasElement {
                opacity: 0.18,
                ..item.clone()
            });
        }
        if !doc.selection.contains(&item.id) {
            return None;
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
            Self::Resize { fixed, corner } => Some(CanvasElement {
                bounds: CanvasRect::between(*fixed, *corner),
                ..item.clone()
            }),
            Self::Vertex { index, at } => {
                let mut preview = item.clone();
                *preview.points.get_mut(*index)? = *at;
                preview.bounds = CanvasRect::enclosing(&preview.points)?;
                Some(preview)
            }
            _ => None,
        }
    }
}
