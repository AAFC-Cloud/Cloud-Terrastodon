use super::CanvasElement;
use super::CanvasElementKind;
use crate::interactive_scene_fields::SceneFields;
use crate::interactive_scene_fields::non_null;
use crate::interactive_scene_fields::set;
use eyre::Result;
use eyre::ensure;
use facet::Facet;

/// Reflection about the center of a single image in canvas coordinates.
#[derive(Clone, Copy, Debug, Facet, PartialEq, Eq)]
#[repr(u8)]
#[facet(rename_all = "lowercase")]
pub enum CanvasImageFlip {
    Horizontal,
    Vertical,
}

impl CanvasImageFlip {
    pub(super) fn apply(self, item: &CanvasElement, fields: &mut SceneFields) -> Result<()> {
        ensure!(
            item.kind == CanvasElementKind::Image,
            "Select an image to flip"
        );
        let mut scale = non_null(fields, "scale")
            .map(facet_json::from_str::<[f64; 2]>)
            .transpose()?
            .unwrap_or([1., 1.]);
        ensure!(
            scale.iter().all(|n| n.abs() == 1.),
            "Cannot flip a nonstandard image scale"
        );
        let axis = match self {
            Self::Horizontal => 0,
            Self::Vertical => 1,
        };
        scale[axis] *= -1.;
        set(fields, "scale", &scale)?;
        // A reflection in world space also reverses the rotation. The
        // unmirrored source rectangle and its natural dimensions stay put.
        if item.angle != 0. {
            set(fields, "angle", &-item.angle)?;
        }
        Ok(())
    }
}

cloud_terrastodon_registry::register_thing!(CanvasImageFlip);
