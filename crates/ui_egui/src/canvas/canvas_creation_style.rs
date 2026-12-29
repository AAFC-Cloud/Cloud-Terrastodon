use cloud_terrastodon_excalidraw::CanvasAction;
use cloud_terrastodon_excalidraw::CanvasDocument;
use cloud_terrastodon_excalidraw::CanvasElementKind;
use cloud_terrastodon_excalidraw::CanvasStyle;
use cloud_terrastodon_excalidraw::CanvasTypeface;

/// Last explicit style choices in this editor. Selection, import, and history
/// navigation do not silently replace the user's drawing preferences.
#[derive(Default)]
pub(super) struct CanvasCreationStyle {
    pub family: CanvasTypeface,
    outline: Option<CanvasStyle>,
    ink: Option<CanvasStyle>,
}

impl CanvasCreationStyle {
    pub fn remember(&mut self, doc: &CanvasDocument, action: &CanvasAction) {
        match action {
            CanvasAction::SetFont { family } => self.family = *family,
            CanvasAction::Style { .. }
            | CanvasAction::PasteStyle { .. }
            | CanvasAction::Arrowhead { .. } => {
                let Some(item) = doc
                    .drawing()
                    .elements
                    .iter()
                    .find(|item| doc.selection.contains(&item.id))
                else {
                    return;
                };
                let Ok(paint) = doc.copied_style() else {
                    return;
                };
                if item.kind == CanvasElementKind::Text && item.can_edit_text() {
                    self.ink = Some(paint);
                } else if item.can_style_stroke() {
                    self.outline = Some(paint);
                }
            }
            _ => {}
        }
    }

    /// Append compatible edits to the insertion so one undo removes the item.
    pub fn insertion(&self, doc: &CanvasDocument, action: &CanvasAction) -> Vec<CanvasAction> {
        let (paint, font) = match action {
            CanvasAction::Shape { .. } | CanvasAction::Path { .. } => {
                (self.outline.as_ref(), false)
            }
            CanvasAction::Text { .. } => (self.ink.as_ref().or(self.outline.as_ref()), true),
            CanvasAction::Label { text }
                if !text.trim().is_empty()
                    && doc
                        .selected()
                        .is_some_and(|item| doc.drawing().label_for(&item.id).is_none()) =>
            {
                (None, true)
            }
            _ => return Vec::new(),
        };
        let mut extra = Vec::new();
        if let Some(paint) = paint {
            extra.push(CanvasAction::PasteStyle {
                style: Box::new(paint.clone()),
            });
        }
        if font && self.family != CanvasTypeface::Sans {
            extra.push(CanvasAction::SetFont {
                family: self.family,
            });
        }
        extra
    }
}
