use super::CanvasElement;
use super::CanvasElementKind;
use crate::ExcalidrawArrowhead;
use crate::interactive_scene_fields::SceneFields;
use crate::interactive_scene_fields::non_null;
use crate::interactive_scene_fields::string;
use facet::Facet;

/// Which [end of an Excalidraw path](https://github.com/excalidraw/excalidraw/blob/82d5847e5/packages/element/src/types.ts#L369-L376)
/// receives a marker, independent of the direction it faces.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Facet)]
#[repr(u8)]
#[facet(rename_all = "lowercase")]
pub enum CanvasPathEnd {
    Start,
    End,
}

impl CanvasPathEnd {
    pub(super) fn key(self) -> &'static str {
        match self {
            Self::Start => "startArrowhead",
            Self::End => "endArrowhead",
        }
    }

    pub(super) fn marker(self, item: &CanvasElement) -> Option<ExcalidrawArrowhead> {
        match self {
            Self::Start => item.start_arrowhead,
            Self::End => item.end_arrowhead,
        }
    }

    pub(super) fn unrecognized(self, item: &CanvasElement, fields: &SceneFields) -> bool {
        item.kind == CanvasElementKind::Arrow
            && self.marker(item).is_none()
            && non_null(fields, self.key()).is_some()
    }

    /// Match packages/element/src/arrowheads.ts. Keep the wire spelling
    /// untouched until this particular endpoint is edited. The drawing
    /// reports any unrecognized non-null marker.
    pub(super) fn read(
        self,
        fields: &SceneFields,
        kind: CanvasElementKind,
    ) -> Option<ExcalidrawArrowhead> {
        if kind != CanvasElementKind::Arrow {
            return None;
        }
        let Some(raw) = fields.get(self.key()) else {
            return (self == Self::End).then_some(ExcalidrawArrowhead::Arrow);
        };
        match facet_json::from_str(raw.as_str()) {
            Ok(head) => head,
            Err(_) => match string(fields, self.key())?.as_str() {
                "dot" => Some(ExcalidrawArrowhead::Circle),
                "crowfoot_one" => Some(ExcalidrawArrowhead::CardinalityOne),
                "crowfoot_many" => Some(ExcalidrawArrowhead::CardinalityMany),
                "crowfoot_one_or_many" => Some(ExcalidrawArrowhead::CardinalityOneOrMany),
                _ => None,
            },
        }
    }
}

cloud_terrastodon_registry::register_thing!(CanvasPathEnd);
