use super::CanvasDocument;
use super::CanvasElement;
use super::CanvasElementKind;
use super::CanvasRect;
use crate::ExcalidrawElementId;
use facet::Facet;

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

    fn searchable_text(&self) -> Option<&str> {
        if self.kind == CanvasElementKind::Unknown {
            return self.source_text.as_deref();
        }
        if let Some(address) = self.resource_address() {
            return Some(address);
        }
        if self.kind == CanvasElementKind::Text {
            return self
                .label
                .as_ref()
                .map(|l| l.original.as_str())
                .filter(|s| !s.is_empty())
                .or(self.source_text.as_deref())
                .or(self.text.as_deref());
        }
        self.text.as_deref().filter(|_| self.has_json_caption())
    }
}

impl CanvasDocument {
    /// Search the original wording, including words split by automatic wrapping.
    /// Keep named frames first, then text in vertical reading order, as in
    /// [Excalidraw search](https://github.com/excalidraw/excalidraw/blob/82d5847e5/packages/excalidraw/components/SearchMenu.tsx).
    /// Within one row CT goes from left to right, independent of z-order.
    /// CT also searches node captions and inert addresses. No assets or links
    /// are opened, and repeated hits share one navigation stop per element.
    pub fn find_text(&self, query: &str) -> Vec<CanvasTextMatch> {
        let needle = query.trim().to_lowercase();
        let mut frames = Vec::new();
        let mut texts = Vec::new();
        if needle.is_empty() {
            return texts;
        }
        for item in &self.drawing().elements {
            let Some(text) = item.searchable_text() else {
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
                text: text.to_owned(),
                occurrences,
            });
        }
        for group in [&mut frames, &mut texts] {
            group.sort_by(|a, b| {
                a.bounds
                    .y
                    .total_cmp(&b.bounds.y)
                    .then_with(|| a.bounds.x.total_cmp(&b.bounds.x))
            });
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
        let wide = doc.apply(&[
            CanvasAction::Select {
                ids: vec![doc.drawing().elements[0].id.clone()],
            },
            CanvasAction::Resize {
                bounds: CanvasRect::between([10., 30.], [820., 190.]),
            },
        ])?;
        assert_eq!(wide.find_text(phrase).len(), 1);
        let reopened = CanvasDocument::open(wide.scene().clone())?;
        assert_eq!(wide.find_text(phrase), reopened.find_text(phrase));
        assert_eq!(wide.drawing(), reopened.drawing());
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
    fn horizontal_search_uses_the_source_wording_and_frame_reveal_preserves_context() -> Result<()>
    {
        let draft = CanvasDocument::open(CanvasScene::blank()?)?.apply(&[
            CanvasAction::Text {
                at: [380., 100.],
                text: "Order right".into(),
            },
            CanvasAction::Text {
                at: [40., 100.],
                text: "Order\nleft".into(),
            },
            CanvasAction::Shape {
                kind: CanvasElementKind::Rectangle,
                bounds: CanvasRect::between([320., 0.], [880., 420.]),
            },
            CanvasAction::Shape {
                kind: CanvasElementKind::Diamond,
                bounds: CanvasRect::between([50., 60.], [180., 215.]),
            },
        ])?;
        let mut scene = draft.scene().clone();
        // An absent owner must not take the unwrapped wording with it.
        set(scene.elements[0].make_mut(), "containerId", &"absent")?;
        set(scene.elements[0].make_mut(), "text", &"Order\nright")?;
        set(scene.elements[1].make_mut(), "originalText", &"Order left")?;
        set(scene.elements[2].make_mut(), "type", &"frame")?;
        set(scene.elements[2].make_mut(), "name", &"Order frame")?;
        let mut doc = CanvasDocument::open(scene)?;
        doc.viewport.zoom = 0.25;
        doc.viewport.center = [0., 0.];
        for item in &doc.drawing().elements[2..] {
            let seen = doc.apply(&[CanvasAction::Reveal {
                id: item.id.clone(),
            }])?;
            assert_eq!(seen.viewport, doc.viewport);
        }
        let hits = doc.find_text("order ");
        assert_eq!(
            hits.iter().map(|h| h.text.as_str()).collect::<Vec<_>>(),
            ["Order frame", "Order left", "Order right"]
        );
        assert_eq!(doc.find_text("order left")[0].id, hits[1].id);
        let legible = doc.apply(&[CanvasAction::Reveal {
            id: hits[1].id.clone(),
        }])?;
        assert!(legible.viewport.zoom > doc.viewport.zoom);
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
