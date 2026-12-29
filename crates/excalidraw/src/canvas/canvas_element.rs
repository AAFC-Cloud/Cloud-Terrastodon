use super::CanvasBinding;
use super::CanvasCard;
use super::CanvasCardKind;
use super::CanvasEdgeCaption;
use super::CanvasElementKind;
use super::CanvasGroupId;
use super::CanvasLabel;
use super::CanvasPathEnd;
use super::CanvasRect;
use super::CanvasReference;
use super::CanvasTypeface;
use super::JsonCanvasEdge;
use super::JsonCanvasNode;
use super::JsonCanvasNodeKind;
use super::JsonCanvasSide;
use super::canvas_binding::BINDING_KEYS;
use super::canvas_record::coordinate;
use crate::ExcalidrawArrowhead;
use crate::ExcalidrawElementId;
use crate::ExcalidrawStrokeStyle;
use crate::interactive_scene_fields::SceneFields;
use crate::interactive_scene_fields::custom_data;
use crate::interactive_scene_fields::json_token;
use crate::interactive_scene_fields::non_null;
use crate::interactive_scene_fields::number;
use crate::interactive_scene_fields::string;
use crate::interactive_scene_fields::token;
use eyre::Context;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;

/// Render and picking projection prepared once when a scene changes. All
/// points are absolute in world space, even for reverse-direction arrows.
#[derive(Clone, Debug, Facet, PartialEq)]
pub struct CanvasElement {
    pub id: ExcalidrawElementId,
    /// Nested Excalidraw membership, from innermost to outermost.
    #[facet(default, skip_serializing_if = Vec::is_empty)]
    pub group_ids: Vec<CanvasGroupId>,
    pub kind: CanvasElementKind,
    pub bounds: CanvasRect,
    pub angle: f64,
    pub stroke: String,
    /// None means a malformed or unsupported style retained in the source record.
    pub stroke_style: Option<ExcalidrawStrokeStyle>,
    pub fill: String,
    pub weight: f64,
    pub opacity: f64,
    pub text: Option<String>,
    /// Original wording before automatic wrapping, or a named frame's
    /// title. Plain text already contains its complete source in `text`.
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub source_text: Option<String>,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub card: Option<Box<CanvasCard>>,
    pub typeface: CanvasTypeface,
    pub font_size: f64,
    pub line_height: f64,
    pub label: Option<CanvasLabel>,
    pub file_id: Option<String>,
    pub uv: [[f64; 2]; 2],
    pub points: Vec<[f64; 2]>,
    pub rounded: bool,
    /// Excalidraw elbow arrows use local quadratic corners regardless
    /// of the generic roundness style.
    #[facet(default)]
    pub elbowed: bool,
    /// Elbow routing stores constraints indexed by segment. Moving an
    /// individual point would invalidate the imported route.
    #[facet(default)]
    pub fixed_route: bool,
    pub start_arrowhead: Option<ExcalidrawArrowhead>,
    pub end_arrowhead: Option<ExcalidrawArrowhead>,
    pub bindings: [Option<CanvasBinding>; 2],
    /// Interchange identity is independent of card layout and rotation.
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub json_node: Option<JsonCanvasNodeKind>,
    pub json_edge: bool,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub json_sides: Option<[JsonCanvasSide; 2]>,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub edge_caption: Option<Box<CanvasEdgeCaption>>,
    pub locked: bool,
    #[facet(flatten)]
    pub reference: CanvasReference,
}

impl CanvasElement {
    pub(super) fn geometry(
        fields: &SceneFields,
        id: &str,
        kind: CanvasElementKind,
    ) -> Result<(CanvasRect, Vec<[f64; 2]>)> {
        let scalar = |key: &str| -> Result<f64> {
            let n = coordinate(fields, key)
                .or_else(|| (kind == CanvasElementKind::Unknown).then_some(0.))
                .ok_or_else(|| eyre!("Element {id} missing {key}"))?;
            ensure!(n.is_finite(), "Invalid {key} on {id}");
            Ok(n)
        };
        let x = scalar("x")?;
        let y = scalar("y")?;
        let mut points = Vec::new();
        let bounds = if kind.is_path() {
            let raw = fields
                .get("points")
                .ok_or_else(|| eyre!("Path {id} missing points"))?;
            points = facet_json::from_str::<Vec<[f64; 2]>>(raw.as_str())
                .wrap_err_with(|| format!("Reading path {id}"))?;
            for point in &mut points {
                point[0] += x;
                point[1] += y;
                ensure!(
                    point.iter().all(|n| n.is_finite()),
                    "Non-finite coordinates in path {id}"
                );
            }
            CanvasRect::enclosing(&points).ok_or_else(|| eyre!("Empty path {id}"))?
        } else {
            CanvasRect::between([x, y], [x + scalar("width")?, y + scalar("height")?])
        };
        bounds.validate()?;
        Ok((bounds, points))
    }

    /// Opacity is clamped for display only. Style transfer reads the
    /// original percentage and uses the same validation as projection.
    pub(super) fn metric(fields: &SceneFields, id: &str, key: &str, default: f64) -> Result<f64> {
        if non_null(fields, key).is_none() {
            return Ok(default);
        }
        number(fields, key)
            .filter(|n| n.is_finite())
            .ok_or_else(|| eyre!("Invalid {key} on {id}"))
    }

    /// Elbow connectors have their own rounding. Excalidraw also has no
    /// corner option for ellipses, freehand strokes or text.
    pub fn can_round(&self) -> bool {
        self.card.is_none()
            && !self.elbowed
            && !self.json_edge
            && matches!(
                self.kind,
                CanvasElementKind::Rectangle
                    | CanvasElementKind::Diamond
                    | CanvasElementKind::Line
                    | CanvasElementKind::Arrow
            )
    }

    pub(super) fn read(fields: &SceneFields) -> Result<Self> {
        let id = string(fields, "id")
            .filter(|s| !s.is_empty())
            .ok_or_else(|| eyre!("Scene element has no ID"))?;
        let name = string(fields, "type").ok_or_else(|| eyre!("Element {id} has no type"))?;
        let kind = CanvasElementKind::from_wire(&name);
        let (bounds, points) = Self::geometry(fields, &id, kind)?;
        let has = |key: &str| non_null(fields, key).is_some();
        let custom = custom_data(fields)
            .wrap_err_with(|| format!("Reading extension fields on element {id}"))?
            .unwrap_or_default();
        let angle = Self::metric(fields, &id, "angle", 0.)?;
        ensure!(
            angle.to_degrees().is_finite() && (angle as f32).is_finite(),
            "Invalid angle on {id}"
        );
        let weight = Self::metric(fields, &id, "strokeWidth", 1.)?;
        ensure!(
            weight >= 0. && weight <= f64::from(f32::MAX),
            "Invalid strokeWidth on {id}"
        );
        let opacity = Self::metric(fields, &id, "opacity", 100.)?.clamp(0., 100.) / 100.;
        let reference = string(&custom, "ctReference");
        let text = string(fields, "text").or_else(|| string(&custom, "ctCaption"));
        let label = if kind == CanvasElementKind::Text {
            CanvasLabel::read(fields)
        } else {
            None
        };
        let source_text = match name.as_str() {
            "frame" | "magicframe" => string(fields, "name"),
            "text" if label.is_none() => {
                string(fields, "originalText").filter(|s| !s.is_empty() && Some(s) != text.as_ref())
            }
            _ => None,
        };
        let mut item = Self {
            id: ExcalidrawElementId(id),
            group_ids: Vec::new(),
            card: None,
            json_node: None,
            kind,
            bounds,
            points,
            reference: CanvasReference::default(),
            bindings: if kind == CanvasElementKind::Arrow {
                BINDING_KEYS.map(|key| CanvasBinding::read(fields, key))
            } else {
                [None, None]
            },
            json_sides: None,
            edge_caption: None,
            json_edge: false,
            angle,
            stroke: string(fields, "strokeColor").unwrap_or_else(|| "#1e1e1e".into()),
            stroke_style: match non_null(fields, "strokeStyle") {
                None | Some("\"solid\"") => Some(ExcalidrawStrokeStyle::Solid),
                Some(raw) => facet_json::from_str(raw).ok(),
            },
            fill: string(fields, "backgroundColor").unwrap_or_else(|| "transparent".into()),
            weight,
            opacity,
            text,
            source_text,
            typeface: CanvasTypeface::from_id(number(fields, "fontFamily")),
            font_size: number(fields, "fontSize")
                .filter(|n| *n > 0. && n.is_finite())
                .unwrap_or(20.),
            line_height: number(fields, "lineHeight")
                .filter(|n| *n > 0. && n.is_finite())
                .unwrap_or(1.25),
            label,
            uv: Self::read_uv(fields, kind)?,
            file_id: string(fields, "fileId"),
            rounded: has("roundness") || token(fields, "strokeSharpness") == Some("\"round\""),
            elbowed: kind == CanvasElementKind::Arrow && token(fields, "elbowed") == Some("true"),
            fixed_route: kind.is_path()
                && (!matches!(token(fields, "elbowed"), None | Some("false" | "null"))
                    || has_fixed_segments(fields)),
            start_arrowhead: CanvasPathEnd::Start.read(fields, kind),
            end_arrowhead: CanvasPathEnd::End.read(fields, kind),
            locked: token(fields, "locked") == Some("true") || kind == CanvasElementKind::Unknown,
        };
        if let Some(raw) = non_null(&custom, "ctJsonEdge") {
            let edge: JsonCanvasEdge = facet_json::from_str(raw)
                .wrap_err_with(|| format!("Reading CT JSON Canvas edge on {}", item.id.0))?;
            ensure!(
                item.kind == CanvasElementKind::Arrow,
                "Conflicting CT edge type on {}",
                item.id.0
            );
            item.json_edge = true;
            // Older CT copies could have absent Excalidraw bindings after
            // moving an edge. Recover its ports from the preserved record
            // without rewriting the imported Excalidraw file.
            for (binding, id) in item.bindings.iter_mut().zip([edge.from_node, edge.to_node]) {
                if binding.is_none() {
                    *binding = Some(CanvasBinding {
                        element_id: id,
                        fixed_point: None,
                        mode: None,
                    });
                }
            }
        }
        let mut resource_allowed = true;
        if let Some(raw) = non_null(&custom, "ctJsonNode") {
            let node: JsonCanvasNode = facet_json::from_str(raw)
                .wrap_err_with(|| format!("Reading CT JSON Canvas node on {}", item.id.0))?;
            let compatible = matches!(
                (item.kind, node.kind),
                (CanvasElementKind::Rectangle, JsonCanvasNodeKind::Group)
                    | (CanvasElementKind::Image, JsonCanvasNodeKind::File)
                    | (
                        CanvasElementKind::Text,
                        JsonCanvasNodeKind::Text
                            | JsonCanvasNodeKind::Link
                            | JsonCanvasNodeKind::File
                    )
            );
            ensure!(
                compatible && !item.json_edge,
                "Conflicting CT JSON Canvas types on {}",
                item.id.0
            );
            item.json_node = Some(node.kind);
            resource_allowed = if let Some(address) = &reference
                && node.kind == JsonCanvasNodeKind::Text
            {
                let original: SceneFields = facet_json::from_str(raw)?;
                node.resource_address(&original) == Some(address.as_str())
            } else {
                false
            };
        }
        let candidate = item.text.as_deref().filter(|_| {
            item.kind == CanvasElementKind::Text && item.label.is_none() && resource_allowed
        });
        item.reference = CanvasReference::read(reference, &custom, fields, candidate);
        Ok(item)
    }

    pub fn resource_address(&self) -> Option<&str> {
        self.reference.resource_address()
    }

    pub fn can_edit_reference(&self) -> bool {
        !self.locked && self.resource_address().is_some()
    }

    /// Resolve display text only for a renderable projection, after the
    /// geometry-only pass that reattaches edges during an edit.
    pub(super) fn layout_card(&mut self) -> Result<()> {
        self.card = None;
        if self.angle == 0. && self.kind != CanvasElementKind::Image {
            let kind = if self.resource_address().is_some() {
                (self.bounds.height >= 46.).then_some(CanvasCardKind::Resource)
            } else {
                self.json_node.map(Into::into)
            };
            if let Some(kind) = kind {
                self.card = Some(Box::new(CanvasCard::layout(self, kind)?));
            }
        }
        Ok(())
    }

    pub fn visible_bounds(&self) -> CanvasRect {
        let mut b = self.route_bounds();
        if let Some(caption) = &self.edge_caption {
            b = b.union(caption.bounds);
        }
        if let Some(card) = &self.card {
            let header = card.header();
            b.y -= header;
            b.height += header;
        }
        let margin = self.weight.max(1.)
            + if (self.start_arrowhead.is_some() || self.end_arrowhead.is_some())
                && (self.rounded || self.json_edge || self.elbowed)
            {
                // Include the longest composite (a zero marker can reach
                // 28.5 units back from the tip of a curved path).
                29. + self.weight
            } else if self.start_arrowhead == Some(ExcalidrawArrowhead::Bar)
                || self.end_arrowhead == Some(ExcalidrawArrowhead::Bar)
            {
                15.
            } else if self.kind.is_path() {
                10. + self.weight
            } else {
                0.
            };
        if self.angle == 0. {
            return b.expand(margin);
        }
        let (s, c) = self.angle.sin_cos();
        let w = b.width * c.abs() + b.height * s.abs();
        let h = b.height * c.abs() + b.width * s.abs();
        // Decorations and curved spans may shift the visible center.
        // The rotation pivot is still the center of the source geometry.
        let [x, y] = self.rotate(b.center(), false);
        CanvasRect {
            x: x - w / 2.,
            y: y - h / 2.,
            width: w,
            height: h,
        }
        .expand(margin)
    }

    pub fn rotate(&self, point: [f64; 2], inverse: bool) -> [f64; 2] {
        self.bounds
            .rotate(point, if inverse { -self.angle } else { self.angle })
    }

    pub fn hit(&self, point: [f64; 2], tolerance: f64) -> bool {
        let point = self.rotate(point, true);
        let tolerance = tolerance + self.weight / 2.;
        if self
            .edge_caption
            .as_ref()
            .is_some_and(|caption| caption.bounds.expand(4. + tolerance).contains(point))
        {
            return true;
        }
        if self.kind.is_path() {
            let path = self.path();
            return path
                .windows(2)
                .any(|pair| distance_to_segment(point, pair[0], pair[1]) <= tolerance)
                || self
                    .arrowheads(&path)
                    .iter()
                    .any(|head| head.hit(point, tolerance));
        }
        let mut b = self.bounds.expand(tolerance);
        if let Some(card) = &self.card {
            b.y -= card.header();
            b.height += card.header();
        }
        if !b.contains(point) {
            return false;
        }
        let [cx, cy] = b.center();
        let x = 2. * (point[0] - cx).abs() / b.width;
        let y = 2. * (point[1] - cy).abs() / b.height;
        match self.kind {
            CanvasElementKind::Ellipse => x * x + y * y <= 1.,
            CanvasElementKind::Diamond => x + y <= 1.,
            _ => true,
        }
    }
}

/// An empty list carries no segment indices. Treat unrecognized non-null
/// data as constrained so editing a point cannot invalidate a future format.
fn has_fixed_segments(fields: &SceneFields) -> bool {
    match token(fields, "fixedSegments") {
        None | Some("null") => false,
        Some(raw) => raw
            .strip_prefix('[')
            .is_none_or(|tail| json_token(tail) != "]"),
    }
}

pub(super) fn distance_to_segment([x, y]: [f64; 2], [ax, ay]: [f64; 2], [bx, by]: [f64; 2]) -> f64 {
    let (dx, dy) = (bx - ax, by - ay);
    let t = (((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy).max(f64::EPSILON)).clamp(0., 1.);
    (x - ax - t * dx).hypot(y - ay - t * dy)
}

cloud_terrastodon_registry::register_thing!(CanvasElement);
