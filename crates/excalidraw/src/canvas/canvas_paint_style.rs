use super::CanvasElement;
use super::CanvasElementKind;
use super::canvas_document::rounding;
use super::canvas_rgba;
use crate::ExcalidrawFillStyle;
use crate::ExcalidrawStrokeStyle;
use crate::interactive_scene_fields::SceneFields;
use crate::interactive_scene_fields::non_null;
use crate::interactive_scene_fields::number;
use crate::interactive_scene_fields::set;
use eyre::Context;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;

/// Only carry paint that the source exposes. An image can lend its opacity
/// without accidentally making a connector transparent or resetting its tips.
#[derive(Clone, Debug, Facet, PartialEq)]
#[repr(u8)]
#[facet(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum CanvasPaintStyle {
    Image {
        opacity: f64,
    },
    Ink {
        opacity: f64,
        stroke: String,
    },
    Outline {
        opacity: f64,
        stroke: String,
        fill: String,
        weight: f64,
        pattern: ExcalidrawStrokeStyle,
        fill_style: ExcalidrawFillStyle,
        roughness: f64,
        rounded: bool,
    },
}

impl CanvasPaintStyle {
    fn fill_style(fields: &SceneFields) -> Result<ExcalidrawFillStyle> {
        Ok(match non_null(fields, "fillStyle") {
            Some(raw) => facet_json::from_str(raw).wrap_err("Unsupported fill style")?,
            None => ExcalidrawFillStyle::Solid,
        })
    }

    fn roughness(fields: &SceneFields) -> Result<f64> {
        Ok(match non_null(fields, "roughness") {
            Some(_) => number(fields, "roughness").ok_or_else(|| eyre!("Invalid roughness"))?,
            None => 0.,
        })
    }

    pub(super) fn read(item: &CanvasElement, fields: &SceneFields) -> Result<Self> {
        let opacity = number(fields, "opacity").unwrap_or(100.);
        let paint = if item.kind == CanvasElementKind::Image {
            Self::Image { opacity }
        } else if item.can_style_stroke() {
            Self::Outline {
                opacity,
                stroke: item.stroke.clone(),
                fill: item.fill.clone(),
                weight: item.weight,
                pattern: item
                    .stroke_style
                    .ok_or_else(|| eyre!("Unsupported stroke pattern"))?,
                fill_style: Self::fill_style(fields)?,
                roughness: Self::roughness(fields)?,
                rounded: item.rounded,
            }
        } else {
            Self::Ink {
                opacity,
                stroke: item.stroke.clone(),
            }
        };
        paint.validate()?;
        Ok(paint)
    }

    fn opacity(&self) -> f64 {
        match self {
            Self::Image { opacity } | Self::Ink { opacity, .. } | Self::Outline { opacity, .. } => {
                *opacity
            }
        }
    }

    fn stroke(&self) -> Option<&str> {
        match self {
            Self::Image { .. } => None,
            Self::Ink { stroke, .. } | Self::Outline { stroke, .. } => Some(stroke),
        }
    }

    pub(super) fn validate(&self) -> Result<()> {
        ensure!(
            (0. ..=100.).contains(&self.opacity()),
            "Opacity must be between 0 and 100 percent"
        );
        if let Some(stroke) = self.stroke() {
            ensure!(canvas_rgba(stroke).is_some(), "Unsupported stroke color");
        }
        if let Self::Outline {
            fill,
            weight,
            roughness,
            ..
        } = self
        {
            ensure!(canvas_rgba(fill).is_some(), "Unsupported fill color");
            ensure!(
                (0. ..=f64::from(f32::MAX)).contains(weight),
                "Invalid stroke width"
            );
            ensure!(
                roughness.is_finite() && *roughness >= 0.,
                "Invalid roughness"
            );
        }
        Ok(())
    }

    pub(super) fn write(&self, item: &CanvasElement, fields: &mut SceneFields) -> Result<()> {
        // Avoid turning omitted defaults, legacy spellings or fractional
        // numeric tokens into fresh revisions on an unchanged paste.
        if number(fields, "opacity").unwrap_or(100.) != self.opacity() {
            set(fields, "opacity", &self.opacity())?;
        }
        if item.kind != CanvasElementKind::Image
            && let Some(stroke) = self.stroke()
            && item.stroke != stroke
        {
            set(fields, "strokeColor", &stroke)?;
        }
        if item.can_style_stroke()
            && let Self::Outline {
                fill,
                weight,
                pattern,
                fill_style,
                roughness,
                rounded,
                ..
            } = self
        {
            if item.fill != *fill {
                set(fields, "backgroundColor", fill)?;
            }
            if item.weight != *weight {
                set(fields, "strokeWidth", weight)?;
            }
            if item
                .stroke_style
                .ok_or_else(|| eyre!("Unsupported stroke pattern"))?
                != *pattern
            {
                set(fields, "strokeStyle", pattern)?;
            }
            if Self::fill_style(fields)? != *fill_style {
                set(fields, "fillStyle", fill_style)?;
            }
            if Self::roughness(fields)? != *roughness {
                set(fields, "roughness", roughness)?;
            }
            if item.rounded != *rounded {
                rounding(fields, item.kind, *rounded)?;
            }
        }
        Ok(())
    }
}

cloud_terrastodon_registry::register_thing!(CanvasPaintStyle);
