use super::CanvasElement;
use super::CanvasPathEnd;
use crate::ExcalidrawArrowhead;
use crate::interactive_scene_fields::SceneFields;
use eyre::Result;
use eyre::eyre;
use facet::Facet;

/// Endpoint decoration in [JSON Canvas 1.0](https://jsoncanvas.org/spec/1.0/#edges).
#[derive(Clone, Copy, Debug, Facet, Eq, PartialEq)]
#[repr(u8)]
#[facet(rename_all = "lowercase")]
pub enum JsonCanvasEnd {
    None,
    Arrow,
}

impl JsonCanvasEnd {
    /// JSON Canvas can retain the presence of a decoration even when
    /// the original symbol is unfamiliar to this version of CT.
    pub(super) fn from_marker(
        end: CanvasPathEnd,
        item: &CanvasElement,
        fields: &SceneFields,
        allow_lossy: bool,
    ) -> Result<Self> {
        match end.marker(item) {
            Some(ExcalidrawArrowhead::Arrow) => Ok(Self::Arrow),
            None if !end.unrecognized(item, fields) => Ok(Self::None),
            _ if allow_lossy => Ok(Self::Arrow),
            _ => Err(eyre!(
                "JSON Canvas can only store a plain arrow or no marker. Allow lossy export or use .excalidraw."
            )),
        }
    }
}
