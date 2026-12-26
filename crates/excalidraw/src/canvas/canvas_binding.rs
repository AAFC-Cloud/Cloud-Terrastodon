use super::CanvasBindingMode;
use super::CanvasDrawing;
use super::CanvasElement;
use super::CanvasElementKind;
use super::CanvasRect;
use crate::ExcalidrawElementId;
use crate::interactive_scene_fields::SceneFields;
use crate::interactive_scene_fields::non_null;
use crate::interactive_scene_fields::set;
use crate::interactive_scene_fields::string;
use eyre::Result;
use facet::Facet;

/// Binding projection for the two ends of an arrow. Legacy focus/gap and
/// extension fields on imported records stay in the original scene. See
/// packages/element/src/{types,binding}.ts at Excalidraw 82d5847e5.
#[derive(Clone, Debug, Facet, PartialEq)]
#[facet(rename_all = "camelCase")]
pub struct CanvasBinding {
    pub element_id: ExcalidrawElementId,
    #[facet(default)]
    pub fixed_point: Option<[f64; 2]>,
    #[facet(default)]
    pub mode: Option<CanvasBindingMode>,
}

pub(super) const BINDING_KEYS: [&str; 2] = ["startBinding", "endBinding"];

impl CanvasBinding {
    pub(super) fn read(fields: &SceneFields, name: &str) -> Option<Self> {
        let raw = non_null(fields, name)?;
        facet_json::from_str(raw).ok().or_else(|| {
            let data: SceneFields = facet_json::from_str(raw).ok()?;
            Some(Self {
                element_id: ExcalidrawElementId(string(&data, "elementId")?),
                fixed_point: None,
                mode: None,
            })
        })
    }

    /// Keep unrelated extension data on a reattached or duplicated endpoint.
    pub(super) fn write(&self, fields: &mut SceneFields, key: &str) -> Result<()> {
        let Some(old) = non_null(fields, key) else {
            return set(fields, key, self);
        };
        let mut data: SceneFields = facet_json::from_str(old)?;
        set(&mut data, "elementId", &self.element_id)?;
        if let Some(p) = self.fixed_point {
            set(&mut data, "fixedPoint", &p)?;
        }
        if let Some(mode) = self.mode {
            set(&mut data, "mode", &mode)?;
        }
        set(fields, key, &data)
    }

    /// Preserve the exact external endpoint on translation, even for older
    /// scenes. On resize keep its displacement from the proportional anchor.
    fn relocated(
        &self,
        point: [f64; 2],
        target: &CanvasElement,
        new: CanvasRect,
        angle: f64,
    ) -> [f64; 2] {
        let old = target.bounds;
        if old.width == new.width && old.height == new.height && target.angle == angle {
            return [point[0] + (new.x - old.x), point[1] + (new.y - old.y)];
        }
        // Fixed points and the gap from an image edge are measured in
        // its local axes. Keep the offset when the owner turns or shrinks.
        let p = target.rotate(point, true);
        let [x, y] = self.fixed_point.unwrap_or_else(|| {
            [
                (p[0] - old.x) / old.width.max(1.),
                (p[1] - old.y) / old.height.max(1.),
            ]
        });
        let next = [
            p[0] + (new.x - old.x) + x * (new.width - old.width),
            p[1] + (new.y - old.y) + y * (new.height - old.height),
        ];
        new.rotate(next, angle)
    }
}

impl CanvasDrawing {
    /// Preview and commit use the very same snapping calculation. With an
    /// index, only the dragged point can acquire or release a binding.
    pub fn snap_arrow(
        &self,
        points: &mut [[f64; 2]],
        zoom: f64,
        index: Option<usize>,
    ) -> [Option<CanvasBinding>; 2] {
        if points.len() < 2 || points.iter().flatten().any(|v| !v.is_finite()) {
            return [None, None];
        }
        let last = points.len() - 1;
        let distance = (15. / (zoom.min(1.) * 1.5)).clamp(15., 30.);
        let candidates = [(0, 1), (last, last - 1)].map(|(i, j)| {
            if index.is_some_and(|idx| idx != i) {
                return None;
            }
            let point = points[i];
            let adjacent = points[j];
            self.elements.iter().rev().find_map(|item| {
                let b = item.bounds;
                if !(item.kind.is_shape() || item.kind == CanvasElementKind::Image)
                    || item.locked
                    || b.width < 1.
                    || b.height < 1.
                    || !item.hit(point, distance)
                    || (item.hit(adjacent, 0.) && item.hit(point, 0.))
                {
                    return None;
                }
                snap(item, item.rotate(point, true), item.rotate(adjacent, true))
            })
        });
        if last == 1
            && let [Some((a, _)), Some((b, _))] = &candidates
            && a.element_id == b.element_id
        {
            return [None, None];
        }
        let mut bindings = [None, None];
        for (side, candidate) in candidates.into_iter().enumerate() {
            if let Some((binding, point)) = candidate {
                points[side * last] = point;
                bindings[side] = Some(binding);
            }
        }
        bindings
    }

    /// Moving one box keeps the bends between separate boxes stationary.
    /// A return arrow carries its bends with its starting anchor, as in
    /// Excalidraw's updateBoundArrow and LinearElementEditor.movePoints.
    pub fn follow_targets(
        &self,
        arrow: &CanvasElement,
        transform: impl Fn(&ExcalidrawElementId, CanvasRect) -> Option<CanvasRect>,
    ) -> Option<CanvasElement> {
        self.follow_frames(arrow, |element| {
            transform(&element.id, element.bounds).map(|bounds| (bounds, element.angle))
        })
    }

    pub(super) fn follow_frames(
        &self,
        arrow: &CanvasElement,
        transform: impl Fn(&CanvasElement) -> Option<(CanvasRect, f64)>,
    ) -> Option<CanvasElement> {
        if arrow.fixed_route || arrow.angle != 0. || arrow.points.len() < 2 {
            return None;
        }
        let mut changed = None;
        for (side, binding) in arrow.bindings.iter().enumerate() {
            if let Some(binding) = binding
                && let Some(target) = self.element(&binding.element_id)
                && let Some((next, angle)) = transform(target)
                && (next != target.bounds || angle != target.angle)
            {
                let result = changed.get_or_insert_with(|| arrow.clone());
                let index = side * (result.points.len() - 1);
                result.points[index] = binding.relocated(arrow.points[index], target, next, angle);
            }
        }
        let mut result = changed?;
        if let [Some(start), Some(end)] = &arrow.bindings
            && start.element_id == end.element_id
        {
            let [x, y] = arrow.points[0];
            let [u, v] = result.points[0];
            let last = result.points.len() - 1;
            for point in &mut result.points[1..last] {
                point[0] += u - x;
                point[1] += v - y;
            }
        }
        result.bounds = CanvasRect::enclosing(&result.points)?;
        Some(result)
    }
}

fn snap(
    target: &CanvasElement,
    point: [f64; 2],
    adjacent: [f64; 2],
) -> Option<(CanvasBinding, [f64; 2])> {
    let b = target.bounds;
    let [cx, cy] = b.center();
    let unit = |[x, y]: [f64; 2]| [2. * (x - cx) / b.width, 2. * (y - cy) / b.height];
    let [mut x, mut y] = unit(point);
    // A drag from the center aims at the next bend. At the rim prefer
    // cardinal anchors when the pointer is close to a side midpoint.
    if x.abs().max(y.abs()) < 0.4 {
        [x, y] = unit(adjacent);
    }
    if x.abs() < 0.12 * y.abs() {
        x = 0.;
    } else if y.abs() < 0.12 * x.abs() {
        y = 0.;
    }
    let divisor = match target.kind {
        CanvasElementKind::Ellipse => x.hypot(y),
        CanvasElementKind::Diamond => x.abs() + y.abs(),
        _ => x.abs().max(y.abs()),
    };
    if !divisor.is_finite() || divisor <= f64::EPSILON {
        return None;
    }
    let (dx, dy) = (x / divisor, y / divisor);
    let fixed = [(dx + 1.) / 2., (dy + 1.) / 2.];
    let gap = 5. + target.weight / 2.;
    let tip = [
        cx + dx * (b.width / 2. + gap),
        cy + dy * (b.height / 2. + gap),
    ];
    Some((
        CanvasBinding {
            element_id: target.id.clone(),
            fixed_point: Some(fixed),
            mode: Some(CanvasBindingMode::Orbit),
        },
        target.rotate(tip, false),
    ))
}

cloud_terrastodon_registry::register_thing!(CanvasBinding);
