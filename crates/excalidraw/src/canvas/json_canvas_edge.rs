use super::CanvasElementKind;
use super::CanvasRect;
use super::JsonCanvasEnd;
use super::JsonCanvasSide;
use super::canvas_document::new_record;
use super::canvas_document::path_geometry;
use super::json_canvas::canvas_color;
use crate::ExcalidrawArrowBinding;
use crate::ExcalidrawArrowhead;
use crate::ExcalidrawElementId;
use crate::interactive_scene_fields::SceneFields;
use crate::interactive_scene_fields::set;
use eyre::Result;
use eyre::eyre;
use facet::Facet;
use std::collections::HashMap;

/// A [JSON Canvas edge](https://jsoncanvas.org/spec/1.0/#edges) referencing two node IDs.
#[derive(Clone, Debug, Facet, PartialEq)]
#[facet(rename_all = "camelCase")]
pub struct JsonCanvasEdge {
    pub id: ExcalidrawElementId,
    pub from_node: ExcalidrawElementId,
    pub from_side: Option<JsonCanvasSide>,
    pub from_end: Option<JsonCanvasEnd>,
    pub to_node: ExcalidrawElementId,
    pub to_side: Option<JsonCanvasSide>,
    pub to_end: Option<JsonCanvasEnd>,
    pub color: Option<String>,
    pub label: Option<String>,
}

impl JsonCanvasEdge {
    pub(super) fn points(
        &self,
        nodes: &HashMap<ExcalidrawElementId, CanvasRect>,
    ) -> Result<Vec<[f64; 2]>> {
        let from = *nodes
            .get(&self.from_node)
            .ok_or_else(|| eyre!("Missing source node {}", self.from_node.0))?;
        let to = *nodes
            .get(&self.to_node)
            .ok_or_else(|| eyre!("Missing target node {}", self.to_node.0))?;
        let a = self
            .from_side
            .unwrap_or_else(|| JsonCanvasSide::facing(from, to.center()))
            .at(from);
        let b = self
            .to_side
            .unwrap_or_else(|| JsonCanvasSide::facing(to, from.center()))
            .at(to);
        if a == b {
            return Ok(vec![
                a,
                [a[0] + 32., a[1] - 36.],
                [a[0] - 32., a[1] - 36.],
                b,
            ]);
        }
        Ok(vec![a, b])
    }

    pub(super) fn record(
        &self,
        original: &SceneFields,
        nodes: &HashMap<ExcalidrawElementId, CanvasRect>,
    ) -> Result<SceneFields> {
        let mut fields = new_record(CanvasElementKind::Arrow, CanvasRect::default())?;
        set(&mut fields, "id", &self.id)?;
        path_geometry(&mut fields, &self.points(nodes)?)?;
        let mut custom = SceneFields::new();
        set(&mut custom, "ctJsonEdge", original)?;
        if let Some(label) = &self.label {
            set(&mut custom, "ctCaption", label)?;
        }
        set(&mut fields, "customData", &custom)?;
        let start =
            (self.from_end == Some(JsonCanvasEnd::Arrow)).then_some(ExcalidrawArrowhead::Arrow);
        let end = (self.to_end != Some(JsonCanvasEnd::None)).then_some(ExcalidrawArrowhead::Arrow);
        set(&mut fields, "startArrowhead", &start)?;
        set(&mut fields, "endArrowhead", &end)?;
        for (name, id) in [
            ("startBinding", &self.from_node),
            ("endBinding", &self.to_node),
        ] {
            set(
                &mut fields,
                name,
                &ExcalidrawArrowBinding {
                    element_id: id.clone(),
                    focus: 0.,
                    gap: 0.,
                },
            )?;
        }
        if let Some(color) = &self.color {
            set(&mut fields, "strokeColor", &canvas_color(color))?;
        }
        Ok(fields)
    }
}
