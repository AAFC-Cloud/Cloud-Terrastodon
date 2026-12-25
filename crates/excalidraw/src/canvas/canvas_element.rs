use super::CanvasBinding;
use super::CanvasCard;
use super::CanvasCardKind;
use super::CanvasEdgeCaption;
use super::CanvasElementKind;
use super::CanvasLabel;
use super::CanvasRect;
use super::CanvasResourceAddress;
use super::JsonCanvasEdge;
use super::JsonCanvasNode;
use super::JsonCanvasNodeKind;
use super::JsonCanvasSide;
use super::canvas_binding::BINDING_KEYS;
use crate::ExcalidrawElementId;
use crate::interactive_scene_fields::SceneFields;
use crate::interactive_scene_fields::custom_data;
use crate::interactive_scene_fields::non_null;
use crate::interactive_scene_fields::number;
use crate::interactive_scene_fields::string;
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
    pub kind: CanvasElementKind,
    pub bounds: CanvasRect,
    pub angle: f64,
    pub stroke: String,
    pub fill: String,
    pub weight: f64,
    pub opacity: f64,
    pub text: Option<String>,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub card: Option<Box<CanvasCard>>,
    pub font_size: f64,
    pub line_height: f64,
    pub label: Option<CanvasLabel>,
    pub file_id: Option<String>,
    pub uv: [[f64; 2]; 2],
    pub points: Vec<[f64; 2]>,
    pub rounded: bool,
    pub start_arrow: bool,
    pub end_arrow: bool,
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
    pub reference: Option<String>,
    /// A consistent inert CT address, distinct from imported file and URL nodes.
    #[facet(default)]
    pub is_resource_reference: bool,
}

impl CanvasElement {
    pub(super) fn read(fields: &SceneFields) -> Result<Self> {
        let id = string(fields, "id")
            .filter(|s| !s.is_empty())
            .ok_or_else(|| eyre!("Scene element has no ID"))?;
        let name = string(fields, "type").ok_or_else(|| eyre!("Element {id} has no type"))?;
        let kind = CanvasElementKind::from_wire(&name);
        let scalar = |key: &str| -> Result<f64> {
            let n = number(fields, key)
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
        let has = |key: &str| non_null(fields, key).is_some();
        let custom = custom_data(fields)
            .wrap_err_with(|| format!("Reading extension fields on element {id}"))?
            .unwrap_or_default();
        let metric = |key: &str, default: f64| -> Result<f64> {
            if !has(key) {
                return Ok(default);
            }
            number(fields, key)
                .filter(|n| n.is_finite())
                .ok_or_else(|| eyre!("Invalid {key} on {id}"))
        };
        let angle = metric("angle", 0.)?;
        ensure!(
            angle.to_degrees().is_finite() && (angle as f32).is_finite(),
            "Invalid angle on {id}"
        );
        let weight = metric("strokeWidth", 1.)?;
        ensure!(
            weight >= 0. && weight <= f64::from(f32::MAX),
            "Invalid strokeWidth on {id}"
        );
        let opacity = metric("opacity", 100.)?.clamp(0., 100.) / 100.;
        let reference = string(&custom, "ctReference");
        let mut item = Self {
            id: ExcalidrawElementId(id),
            card: None,
            json_node: None,
            kind,
            bounds,
            points,
            reference,
            is_resource_reference: false,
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
            fill: string(fields, "backgroundColor").unwrap_or_else(|| "transparent".into()),
            weight,
            opacity,
            text: string(fields, "text").or_else(|| string(&custom, "ctCaption")),
            font_size: number(fields, "fontSize")
                .filter(|n| *n > 0. && n.is_finite())
                .unwrap_or(20.),
            line_height: number(fields, "lineHeight")
                .filter(|n| *n > 0. && n.is_finite())
                .unwrap_or(1.25),
            label: if kind == CanvasElementKind::Text {
                CanvasLabel::read(fields)
            } else {
                None
            },
            uv: Self::read_uv(fields, kind)?,
            file_id: string(fields, "fileId"),
            rounded: has("roundness")
                || fields
                    .get("strokeSharpness")
                    .is_some_and(|v| v.as_str() == "\"round\""),
            start_arrow: has("startArrowhead"),
            end_arrow: has("endArrowhead")
                || (kind == CanvasElementKind::Arrow && !fields.contains_key("endArrowhead")),
            locked: fields.get("locked").is_some_and(|v| v.as_str() == "true")
                || kind == CanvasElementKind::Unknown,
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
            resource_allowed = if let Some(address) = &item.reference
                && node.kind == JsonCanvasNodeKind::Text
            {
                let original: SceneFields = facet_json::from_str(raw)?;
                node.resource_address(&original) == Some(address.as_str())
            } else {
                false
            };
        }
        if item.kind == CanvasElementKind::Text
            && item.label.is_none()
            && resource_allowed
            && let (Some(address), Some(display)) = (&item.reference, &item.text)
        {
            item.is_resource_reference =
                CanvasResourceAddress::matches_text(address, &custom, fields, display);
        }
        Ok(item)
    }

    pub fn resource_address(&self) -> Option<&str> {
        self.reference
            .as_deref()
            .filter(|_| self.is_resource_reference)
    }

    pub fn can_edit_reference(&self) -> bool {
        !self.locked && self.resource_address().is_some()
    }

    /// Resolve display text only for a renderable projection, after the
    /// geometry-only pass that reattaches edges during an edit.
    pub(super) fn layout_card(&mut self) -> Result<()> {
        self.card = None;
        if self.angle == 0. && self.kind != CanvasElementKind::Image {
            let kind = if self.is_resource_reference && self.bounds.height >= 46. {
                Some(CanvasCardKind::Resource)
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
            + if self.kind.is_path() {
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
        let [x, y] = b.center();
        CanvasRect {
            x: x - w / 2.,
            y: y - h / 2.,
            width: w,
            height: h,
        }
        .expand(margin)
    }

    pub fn rotate(&self, point: [f64; 2], inverse: bool) -> [f64; 2] {
        if self.angle == 0. {
            return point;
        }
        let [cx, cy] = self.bounds.center();
        let (s, c) = (if inverse { -self.angle } else { self.angle }).sin_cos();
        let [dx, dy] = [point[0] - cx, point[1] - cy];
        [cx + dx * c - dy * s, cy + dx * s + dy * c]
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
            return self
                .path()
                .windows(2)
                .any(|pair| distance_to_segment(point, pair[0], pair[1]) <= tolerance);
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

    /// A continuous interpolating spline for rounded multi-point lines.
    /// The painter, hit test and static export share the same geometry.
    pub fn path(&self) -> std::borrow::Cow<'_, [[f64; 2]]> {
        self.routed_curve()
            .unwrap_or_else(|| interpolated_path(&self.points, self.rounded))
    }
}

pub fn interpolated_path(points: &[[f64; 2]], rounded: bool) -> std::borrow::Cow<'_, [[f64; 2]]> {
    if !rounded || points.len() < 3 {
        return std::borrow::Cow::Borrowed(points);
    }
    let mut path = Vec::with_capacity((points.len() - 1) * 12 + 1);
    path.push(points[0]);
    for i in 0..points.len() - 1 {
        let a = points[i.saturating_sub(1)];
        let b = points[i];
        let c = points[i + 1];
        let d = points[(i + 2).min(points.len() - 1)];
        for step in 1..=12 {
            let t = f64::from(step) / 12.;
            let coord = |j: usize| {
                b[j] + t
                    * 0.5
                    * ((c[j] - a[j])
                        + t * ((2. * a[j] - 5. * b[j] + 4. * c[j] - d[j])
                            + t * (3. * (b[j] - c[j]) + d[j] - a[j])))
            };
            path.push([coord(0), coord(1)]);
        }
    }
    std::borrow::Cow::Owned(path)
}

fn distance_to_segment([x, y]: [f64; 2], [ax, ay]: [f64; 2], [bx, by]: [f64; 2]) -> f64 {
    let (dx, dy) = (bx - ax, by - ay);
    let t = (((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy).max(f64::EPSILON)).clamp(0., 1.);
    (x - ax - t * dx).hypot(y - ay - t * dy)
}

cloud_terrastodon_registry::register_thing!(CanvasElement);
