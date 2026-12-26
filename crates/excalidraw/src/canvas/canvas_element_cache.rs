use super::CanvasDocument;
use super::CanvasElement;
use super::CanvasElementKind;
use super::canvas_record::CanvasRecord;
use crate::interactive_scene_fields::deleted;
use crate::interactive_scene_fields::non_null;
use crate::interactive_scene_fields::token;
use eyre::Result;
use std::collections::HashMap;

/// Borrow prepared geometry only for the duration of an edit. The wire ID
/// locates a candidate across deletions and layer changes. An ID and
/// version alone never establish that two rows have the same content.
#[derive(Default)]
pub(super) struct CanvasElementCache<'a> {
    by_id: HashMap<&'a str, (&'a CanvasRecord, &'a CanvasElement)>,
}

impl<'a> CanvasElementCache<'a> {
    pub fn new(before: &'a CanvasDocument) -> Self {
        // A document projects each live record in paint order. A label's
        // owner can change its position or disappear, including when the
        // previous projection demoted a stale label to ordinary text.
        // Likewise, JSON edge tangents depend on the connected nodes.
        let by_id = before
            .scene()
            .elements
            .iter()
            .filter(|row| !deleted(row))
            .zip(&before.drawing().elements)
            .filter(|(row, item)| {
                !item.json_edge
                    && (item.kind != CanvasElementKind::Text
                        || non_null(row, "containerId").is_none())
            })
            .filter_map(|(row, item)| Some((token(row, "id")?, (row, item))))
            .collect();
        Self { by_id }
    }

    fn candidate(&self, row: &CanvasRecord) -> Option<(&'a CanvasRecord, &'a CanvasElement)> {
        if self.by_id.is_empty() {
            return None;
        }
        self.by_id.get(token(row, "id")?).copied()
    }

    /// Reattaching JSON Canvas edges needs only a node's kind and bounds.
    /// Avoid copying prepared elements or laying out cards for this pass.
    pub fn get(&self, row: &CanvasRecord) -> Option<&'a CanvasElement> {
        let (original, item) = self.candidate(row)?;
        original.shares_fields(row).then_some(item)
    }

    pub fn project(&self, row: &CanvasRecord) -> Result<CanvasElement> {
        if let Some((original, item)) = self.candidate(row) {
            if original.shares_fields(row) {
                return Ok(item.clone());
            }
            if original.same_except_position(row) {
                // Derive geometry from the edited wire values. Adding a
                // delta to the old rectangle could introduce rounding
                // differences or lose an imported negative dimension.
                let mut moved = item.clone();
                (moved.bounds, moved.points) = CanvasElement::geometry(row, &item.id.0, item.kind)?;
                moved.layout_card()?;
                return Ok(moved);
            }
        }
        let mut item = CanvasElement::read(row)?;
        item.layout_card()?;
        Ok(item)
    }
}

#[cfg(test)]
mod tests {
    use super::CanvasDocument;
    use crate::CanvasAction;
    use crate::CanvasDrawing;
    use crate::CanvasElementKind;
    use crate::CanvasRect;
    use crate::CanvasScene;
    use crate::interactive_scene_fields::set;
    use eyre::Result;

    #[test]
    fn moving_mixed_content_reopens_with_the_same_precise_geometry_and_style() -> Result<()> {
        let draft = CanvasDocument::open(CanvasScene::blank()?)?.apply(&[
            CanvasAction::Shape {
                kind: CanvasElementKind::Rectangle,
                bounds: CanvasRect::between([103.7, -15.6], [343.7, 134.3]),
            },
            CanvasAction::Reference {
                at: [-340.34, 259.09],
                address: "ct excalidraw list".parse()?,
            },
            CanvasAction::Path {
                kind: CanvasElementKind::Arrow,
                points: vec![[120.33, -120.27], [560.2, 300.1], [350.182, 410.4]],
                curved: true,
                bind: false,
            },
        ])?;
        let mut scene = draft.scene().clone();
        set(scene.elements[0].make_mut(), "width", &-201.11)?;
        let doc = CanvasDocument::open(scene)?;
        let shift = CanvasAction::Move {
            delta: [-211.24, 110.39],
        };
        let moved = doc.apply(&[CanvasAction::SelectAll, shift.clone()])?;
        assert_eq!(*moved.drawing(), CanvasDrawing::read(moved.scene())?);
        assert!(moved.drawing().elements[0].bounds.x < -300.);
        assert_ne!(
            moved.drawing().elements[2].points,
            doc.drawing().elements[2].points
        );
        let styled = doc.apply(&[
            CanvasAction::Select {
                ids: vec![doc.drawing().elements[0].id.clone()],
            },
            CanvasAction::Style {
                stroke: Some("#116433".into()),
                fill: None,
                weight: None,
                pattern: None,
                rounded: None,
                opacity: None,
            },
            shift,
        ])?;
        assert_eq!(styled.selected().unwrap().stroke, "#116433");
        assert_eq!(*styled.drawing(), CanvasDrawing::read(styled.scene())?);
        Ok(())
    }

    #[test]
    fn clearing_a_label_can_promote_an_unchanged_second_claimant() -> Result<()> {
        let draft = CanvasDocument::open(CanvasScene::blank()?)?.apply(&[
            CanvasAction::Shape {
                kind: CanvasElementKind::Rectangle,
                bounds: CanvasRect::between([0., 0.], [250., 100.]),
            },
            CanvasAction::Label {
                text: "First".into(),
            },
            CanvasAction::Text {
                at: [70., 32.],
                text: "Second".into(),
            },
        ])?;
        // External scenes can name the same owner twice. Initially CT
        // resolves the first claimant and displays the other as free text.
        let owner = draft.drawing().elements[0].id.clone();
        let second = draft.drawing().elements[2].id.clone();
        let mut scene = draft.scene().clone();
        set(scene.elements[2].make_mut(), "containerId", &owner)?;
        let before = CanvasDocument::open(scene)?;
        assert!(before.drawing().element(&second).unwrap().label.is_none());
        assert!(!before.drawing().warnings.is_empty());
        let after = before.apply(&[
            CanvasAction::Select {
                ids: vec![owner.clone()],
            },
            CanvasAction::Label {
                text: String::new(),
            },
        ])?;
        assert_eq!(after.drawing().label_for(&owner).unwrap().id, second);
        assert!(after.drawing().warnings.is_empty());
        assert_eq!(*after.drawing(), CanvasDrawing::read(after.scene())?);
        // The first label's tombstone is still between the owner and
        // the live label. Further updates must reach the latter.
        let renamed = after.apply(&[CanvasAction::Label {
            text: "Replacement".into(),
        }])?;
        let live = renamed.drawing().label_for(&owner).unwrap();
        assert_eq!(live.id, second);
        assert_eq!(live.text.as_deref(), Some("Replacement"));
        assert_eq!(after.scene().elements[1], renamed.scene().elements[1]);
        assert_eq!(*renamed.drawing(), CanvasDrawing::read(renamed.scene())?);
        assert_eq!(
            before.drawing().label_for(&owner).unwrap().text.as_deref(),
            Some("First")
        );
        Ok(())
    }
}
