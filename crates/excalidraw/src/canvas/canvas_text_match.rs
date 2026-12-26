use super::CanvasDocument;
use super::CanvasElement;
use super::CanvasElementKind;
use super::CanvasRect;
use crate::ExcalidrawElementId;
use crate::interactive_scene_fields::SceneFields;
use crate::interactive_scene_fields::deleted;
use crate::interactive_scene_fields::string;
use facet::Facet;
use std::borrow::Cow;

/// One matching element with its original wording and number of literal
/// matches. Bound text keeps its own ID. Inline captions keep their edge ID.
#[derive(Clone, Debug, Facet, PartialEq)]
pub struct CanvasTextMatch {
    pub id: ExcalidrawElementId,
    pub bounds: CanvasRect,
    pub text: String,
    pub occurrences: usize,
}

impl CanvasElement {
    pub(super) fn reveal_bounds(&self) -> CanvasRect {
        if let Some(caption) = &self.edge_caption {
            return caption.bounds;
        }
        if let Some(header) = self
            .card
            .as_ref()
            .map(|card| card.header())
            .filter(|h| *h > 0.)
        {
            return CanvasRect {
                y: self.bounds.y - header,
                height: header,
                ..self.bounds
            };
        }
        self.visible_bounds()
    }

    fn searchable_text(&self, fields: &SceneFields) -> Option<Cow<'_, str>> {
        if self.kind == CanvasElementKind::Unknown {
            return match string(fields, "type").as_deref() {
                Some("frame" | "magicframe") => string(fields, "name").map(Cow::Owned),
                _ => None,
            };
        }
        if let Some(address) = self.resource_address() {
            return Some(Cow::Borrowed(address));
        }
        if self.kind == CanvasElementKind::Text {
            if let Some(label) = &self.label
                && !label.original.is_empty()
            {
                return Some(Cow::Borrowed(&label.original));
            }
            if let Some(wording) = string(fields, "originalText").filter(|s| !s.is_empty()) {
                return Some(Cow::Owned(wording));
            }
        } else if !self.has_json_caption() {
            return None;
        }
        self.text.as_deref().map(Cow::Borrowed)
    }
}

impl CanvasDocument {
    /// Search the original wording, including words split by automatic wrapping.
    /// Keep named frames first, then text in vertical reading order, as in
    /// [Excalidraw search](https://github.com/excalidraw/excalidraw/blob/82d5847e5/packages/excalidraw/components/SearchMenu.tsx).
    /// CT also searches node captions and inert addresses. No assets or links
    /// are opened, and repeated hits share one navigation stop per element.
    pub fn find_text(&self, query: &str) -> Vec<CanvasTextMatch> {
        let needle = query.trim().to_lowercase();
        let mut frames = Vec::new();
        let mut texts = Vec::new();
        if needle.is_empty() {
            return texts;
        }
        let visible = self.scene().elements.iter().filter(|f| !deleted(f));
        for (item, fields) in self.drawing().elements.iter().zip(visible) {
            let Some(text) = item.searchable_text(fields) else {
                continue;
            };
            let occurrences = text.to_lowercase().matches(needle.as_str()).count();
            if occurrences == 0 {
                continue;
            }
            let group = if item.kind == CanvasElementKind::Unknown {
                &mut frames
            } else {
                &mut texts
            };
            group.push(CanvasTextMatch {
                id: item.id.clone(),
                bounds: item.reveal_bounds(),
                text: text.into_owned(),
                occurrences,
            });
        }
        for group in [&mut frames, &mut texts] {
            group.sort_by(|a, b| a.bounds.y.total_cmp(&b.bounds.y));
        }
        frames.append(&mut texts);
        frames
    }
}

cloud_terrastodon_registry::register_thing!(CanvasTextMatch);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CanvasAction;
    use crate::CanvasScene;
    use crate::JsonCanvas;
    use crate::interactive_scene_fields::set;
    use eyre::Result;

    #[test]
    fn only_live_wording_and_named_frames_are_navigable() -> Result<()> {
        let base = CanvasDocument::open(CanvasScene::blank()?)?.apply(&[
            CanvasAction::Text {
                at: [0., 220.],
                text: "Café [2] and café [2]".into(),
            },
            CanvasAction::Text {
                at: [0., 0.],
                text: "Café [2] hidden".into(),
            },
            CanvasAction::Text {
                at: [0., -150.],
                text: "Café [2] notes".into(),
            },
            CanvasAction::Shape {
                kind: CanvasElementKind::Rectangle,
                bounds: CanvasRect::between([0., 350.], [210., 480.]),
            },
            CanvasAction::Shape {
                kind: CanvasElementKind::Rectangle,
                bounds: CanvasRect::between([0., 510.], [210., 720.]),
            },
        ])?;
        let mut scene = base.scene().clone();
        set(scene.elements[0].make_mut(), "locked", &true)?;
        set(scene.elements[1].make_mut(), "isDeleted", &true)?;
        set(scene.elements[2].make_mut(), "vendor", &"do not find this")?;
        set(scene.elements[3].make_mut(), "type", &"frame")?;
        set(scene.elements[3].make_mut(), "name", &"Café [2] Frame")?;
        set(scene.elements[4].make_mut(), "type", &"unknown")?;
        set(scene.elements[4].make_mut(), "name", &"Café [2] internal")?;
        let doc = CanvasDocument::open(scene)?;
        assert!(doc.find_text("vendor").is_empty());
        assert!(doc.find_text("do not find").is_empty());
        assert!(doc.find_text("\n\t").is_empty());
        let hits = doc.find_text("  CAFÉ [2]  ");
        assert_eq!(
            hits.iter()
                .map(|h| (h.text.as_str(), h.occurrences))
                .collect::<Vec<_>>(),
            [
                ("Café [2] Frame", 1),
                ("Café [2] notes", 1),
                ("Café [2] and café [2]", 2)
            ]
        );
        let hidden = base.drawing().elements[1].id.clone();
        assert!(doc.apply(&[CanvasAction::Reveal { id: hidden }]).is_err());
        let visible = doc.apply(&[CanvasAction::Reveal {
            id: hits[2].id.clone(),
        }])?;
        assert!(doc.same_content(&visible));
        assert!(visible.viewport.bounds().contains(hits[2].bounds.center()));
        Ok(())
    }

    #[test]
    fn reveal_tracks_the_unwrapped_label_without_moving_its_owner_or_selection() -> Result<()> {
        let phrase = "Review launch plan";
        let mut doc = CanvasDocument::open(CanvasScene::blank()?)?.apply(&[
            CanvasAction::Shape {
                kind: CanvasElementKind::Rectangle,
                bounds: CanvasRect::between([10., 30.], [120., 72.]),
            },
            CanvasAction::Label {
                text: phrase.into(),
            },
            CanvasAction::Reference {
                at: [12000., 2500.],
                address: "ct excalidraw list".parse()?,
            },
        ])?;
        let found = doc.find_text(phrase);
        let hit = found.first().unwrap();
        let label = doc.drawing().element(&hit.id).unwrap();
        assert!(label.label.is_some());
        assert_ne!(label.text.as_deref(), Some(phrase));
        assert_eq!(doc.find_text("EXCALIDRAW")[0].id, doc.selection[0]);
        doc.viewport.zoom = 0.02;
        let reveal = CanvasAction::Reveal { id: hit.id.clone() };
        let near = doc.apply(std::slice::from_ref(&reveal))?;
        assert_eq!(near.viewport.center, hit.bounds.center());
        assert_eq!(near.viewport.zoom, 1.);
        assert_eq!(near.selection, doc.selection);
        assert!(doc.same_content(&near));
        let mut legible = near;
        legible.viewport.center[0] += 30.;
        assert_eq!(legible.apply(&[reveal])?.viewport, legible.viewport);
        Ok(())
    }

    #[test]
    fn json_canvas_targets_the_inline_caption_and_its_group_heading() -> Result<()> {
        let sample = include_str!("../../tests/fixtures/jsoncanvas/sample.canvas");
        let mut canvas: JsonCanvas = facet_json::from_str(sample)?;
        canvas.edges[0].label = Some("Jump between nodes".into());
        let doc = CanvasDocument::open(JsonCanvas::import(&facet_json::to_string(&canvas)?)?)?;
        let caption = &doc.find_text("between nodes")[0];
        let edge = doc.drawing().element(&caption.id).unwrap();
        assert_eq!(caption.bounds, edge.edge_caption.as_ref().unwrap().bounds);
        let heading = &doc.find_text("json canvas")[0];
        let group = doc.drawing().element(&heading.id).unwrap();
        assert_eq!(heading.bounds.end()[1], group.bounds.y);
        assert_eq!(doc.find_text("READMe.MD").len(), 1);
        assert_eq!(doc.find_text("spec/1.0.md").len(), 2);
        Ok(())
    }
}
