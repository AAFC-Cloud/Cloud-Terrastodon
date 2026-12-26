use super::CanvasDocument;
use super::CanvasElement;
use super::CanvasElementKind;
use super::CanvasPaintStyle;
use super::CanvasPathEnd;
use crate::ExcalidrawArrowhead;
use crate::interactive_scene_fields::SceneFields;
use crate::interactive_scene_fields::set;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;
use std::collections::HashSet;

/// A portable paint snapshot. As in [Excalidraw](https://github.com/excalidraw/excalidraw/blob/82d5847e5/packages/excalidraw/actions/actionStyles.ts),
/// a bound label has independent paint and only arrows exchange arrowheads.
/// Text, geometry, asset identifiers and addresses stay out of the snapshot.
#[derive(Clone, Debug, Facet, PartialEq)]
#[facet(deny_unknown_fields)]
pub struct CanvasStyle {
    paint: CanvasPaintStyle,
    #[facet(default)]
    label: Option<CanvasPaintStyle>,
    #[facet(default)]
    arrowheads: Option<[Option<ExcalidrawArrowhead>; 2]>,
}

impl CanvasDocument {
    pub fn copied_style(&self) -> Result<CanvasStyle> {
        // The first selected element in drawing order, independent of the
        // order in which the user selected a group or extended a selection.
        let ids = self.selection.iter().collect::<HashSet<_>>();
        let item = self
            .drawing()
            .elements
            .iter()
            .find(|e| ids.contains(&e.id))
            .ok_or_else(|| eyre!("Select an element to copy its style"))?;
        let fields = &self.scene().elements[self.record_index(&item.id)?];
        let arrowheads = if item.kind == CanvasElementKind::Arrow {
            CanvasStyle::check_markers(item, fields)?;
            Some([item.start_arrowhead, item.end_arrowhead])
        } else {
            None
        };
        let label = self
            .drawing()
            .label_for(&item.id)
            .map(|text| {
                let row = &self.scene().elements[self.record_index(&text.id)?];
                CanvasPaintStyle::read(text, row)
            })
            .transpose()?;
        Ok(CanvasStyle {
            paint: CanvasPaintStyle::read(item, fields)?,
            label,
            arrowheads,
        })
    }
}

impl CanvasStyle {
    pub(super) fn validate(&self) -> Result<()> {
        self.paint.validate()?;
        if let Some(label) = &self.label {
            ensure!(
                matches!(label, CanvasPaintStyle::Ink { .. }),
                "Expected label ink"
            );
            label.validate()?;
        }
        if self.arrowheads.is_some() {
            ensure!(
                matches!(self.paint, CanvasPaintStyle::Outline { .. }),
                "Expected arrow paint"
            );
        }
        Ok(())
    }

    pub(super) fn has_label(&self) -> bool {
        self.label.is_some()
    }

    fn check_markers(item: &CanvasElement, fields: &SceneFields) -> Result<()> {
        ensure!(
            ![CanvasPathEnd::Start, CanvasPathEnd::End]
                .into_iter()
                .any(|end| end.unrecognized(item, fields)),
            "Choose a supported arrowhead before transferring this arrow style"
        );
        Ok(())
    }

    pub(super) fn write(&self, item: &CanvasElement, fields: &mut SceneFields) -> Result<()> {
        if item.label.is_some() {
            if let Some(label) = &self.label {
                label.write(item, fields)?;
            }
            return Ok(());
        }
        self.paint.write(item, fields)?;
        if item.kind == CanvasElementKind::Arrow
            && let Some(markers) = self.arrowheads
        {
            Self::check_markers(item, fields)?;
            for (end, marker) in [CanvasPathEnd::Start, CanvasPathEnd::End]
                .into_iter()
                .zip(markers)
            {
                if end.marker(item) != marker {
                    set(fields, end.key(), &marker)?;
                }
            }
        }
        Ok(())
    }
}

cloud_terrastodon_registry::register_thing!(CanvasStyle);
