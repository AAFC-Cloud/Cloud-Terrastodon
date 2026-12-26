use super::CanvasBinding;
use super::CanvasBindingMode;
use super::CanvasBranchCount;
use super::CanvasDocument;
use super::CanvasDrawing;
use super::CanvasElement;
use super::CanvasElementKind;
use super::CanvasRect;
use super::canvas_binding::BINDING_KEYS;
use super::canvas_document::new_record;
use super::canvas_document::path_geometry;
use super::canvas_record::CanvasRecord;
use crate::ExcalidrawArrowhead;
use crate::ExcalidrawElementId;
use crate::interactive_scene_fields::set;
use crate::interactive_scene_fields::string;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;
use std::collections::HashMap;
use std::collections::HashSet;

/// The direction of a flowchart branch, as in [Excalidraw's flowchart
/// interaction](https://github.com/excalidraw/excalidraw/blob/82d5847e5/packages/element/src/flowchart.ts).
#[derive(Clone, Copy, Debug, Eq, PartialEq, Facet)]
#[repr(u8)]
#[facet(rename_all = "lowercase")]
pub enum CanvasBranchDirection {
    Left,
    Right,
    Up,
    Down,
}

const GAP: f64 = 100.;

impl CanvasDocument {
    /// Only an independent, editable shape can start a branch. JSON
    /// Canvas cards and groups retain their original interchange roles.
    pub fn branch_source(&self) -> Option<&CanvasElement> {
        self.selected().filter(|item| {
            item.kind.is_shape()
                && !item.locked
                && item.angle == 0.
                && item.json_node.is_none()
                && item.bounds.width > 0.
                && item.bounds.height > 0.
        })
    }
}

impl CanvasBranchDirection {
    fn axis(self) -> usize {
        usize::from(matches!(self, Self::Up | Self::Down))
    }

    fn sign(self) -> f64 {
        match self {
            Self::Left | Self::Up => -1.,
            Self::Right | Self::Down => 1.,
        }
    }

    pub(super) fn records(
        self,
        doc: &CanvasDocument,
        count: CanvasBranchCount,
    ) -> Result<(Vec<CanvasRecord>, CanvasRect)> {
        let source = doc.branch_source().ok_or_else(|| {
            eyre!("Select one unlocked, unrotated rectangle, ellipse or diamond to add a branch")
        })?;
        let template = &doc.scene().elements[doc.record_index(&source.id)?];
        let positions = self.positions(doc.drawing(), source, count)?;
        let mut records = Vec::with_capacity(usize::from(count.get()) * 2);
        for bounds in positions {
            let mut child = new_record(source.kind, bounds)?;
            let id = ExcalidrawElementId(
                string(&child, "id").ok_or_else(|| eyre!("Missing branch ID"))?,
            );
            let mut arrow = new_record(CanvasElementKind::Arrow, CanvasRect::default())?;
            for key in [
                "strokeColor",
                "strokeStyle",
                "strokeWidth",
                "opacity",
                "roughness",
            ] {
                if let Some(value) = template.get(key) {
                    child.insert(key.to_owned(), value.clone());
                    arrow.insert(key.to_owned(), value.clone());
                }
            }
            for key in [
                "backgroundColor",
                "fillStyle",
                "roundness",
                "strokeSharpness",
            ] {
                if let Some(value) = template.get(key) {
                    child.insert(key.to_owned(), value.clone());
                }
            }
            let (start, a) = self.port(&source.id, source.bounds, self.sign());
            let (end, b) = self.port(&id, bounds, -self.sign());
            start.write(&mut arrow, BINDING_KEYS[0])?;
            end.write(&mut arrow, BINDING_KEYS[1])?;
            set(&mut arrow, "endArrowhead", &ExcalidrawArrowhead::Arrow)?;
            set(&mut arrow, "elbowed", &false)?;
            let axis = self.axis();
            if (a[1 - axis] - b[1 - axis]).abs() < 1e-6 {
                path_geometry(&mut arrow, &[a, b])?;
            } else {
                // Regular editable bends keep both ports live when a
                // child moves. Imported fixed elbows have different rules.
                let mid = a[axis].midpoint(b[axis]);
                let (mut p, mut q) = (a, b);
                p[axis] = mid;
                q[axis] = mid;
                path_geometry(&mut arrow, &[a, p, q, b])?;
            }
            records.push(child.into());
            records.push(arrow.into());
        }
        Ok((records, source.visible_bounds()))
    }

    fn port(
        self,
        id: &ExcalidrawElementId,
        bounds: CanvasRect,
        sign: f64,
    ) -> (CanvasBinding, [f64; 2]) {
        let mut fixed = [0.5, 0.5];
        fixed[self.axis()] = (sign + 1.) * 0.5;
        let mut point = bounds.center();
        point[self.axis()] += sign * ([bounds.width, bounds.height][self.axis()] * 0.5 + 6.);
        (
            CanvasBinding {
                element_id: id.clone(),
                fixed_point: Some(fixed),
                mode: Some(CanvasBindingMode::Orbit),
            },
            point,
        )
    }

    fn positions(
        self,
        drawing: &CanvasDrawing,
        source: &CanvasElement,
        count: CanvasBranchCount,
    ) -> Result<Vec<CanvasRect>> {
        let axis = self.axis();
        let cross = 1 - axis;
        let parent = source.bounds;
        let size = [parent.width, parent.height];
        let mut origin = [parent.x, parent.y];
        origin[axis] += self.sign() * (size[axis] + GAP);
        let step = size[cross] + GAP;
        let extra = f64::from(count.get() - 1) * step;
        let span = size[cross] + extra;
        let ideal = origin[cross] - extra * 0.5;
        ensure!(
            origin[axis].is_finite() && ideal.is_finite() && span.is_finite(),
            "The branch extends beyond the drawing range"
        );

        let mut occupied = Vec::new();
        let connected = component(drawing, &source.id);
        for item in &drawing.elements {
            if item.id == source.id || item.kind.is_path() || !connected.contains(&item.id) {
                continue;
            }
            let bounds = if item.angle == 0. {
                item.bounds
            } else {
                item.visible_bounds()
            };
            let start = [bounds.x, bounds.y];
            let end = bounds.end();
            // Keep the creation row one gap from the source. Slide only
            // across that row, so unrelated drawings never push it away.
            if end[axis] > origin[axis] - GAP + 1e-6
                && start[axis] < origin[axis] + size[axis] + GAP - 1e-6
            {
                occupied.push([start[cross] - GAP, end[cross] + GAP]);
            }
        }
        let first = nearest_start(ideal, span, occupied)?;
        (0..count.get())
            .map(|index| {
                origin[cross] = first + f64::from(index) * step;
                let bounds = CanvasRect {
                    x: origin[0],
                    y: origin[1],
                    ..parent
                };
                bounds.validate()?;
                Ok(bounds)
            })
            .collect()
    }
}

/// Examine each fully attached arrow in either direction. Siblings can
/// share a parent without being directly connected to one another.
fn component<'a>(
    drawing: &'a CanvasDrawing,
    root: &'a ExcalidrawElementId,
) -> HashSet<&'a ExcalidrawElementId> {
    let mut adjacent: HashMap<_, Vec<_>> = HashMap::new();
    for item in &drawing.elements {
        if let [Some(start), Some(end)] = &item.bindings {
            adjacent
                .entry(&start.element_id)
                .or_default()
                .push(&end.element_id);
            adjacent
                .entry(&end.element_id)
                .or_default()
                .push(&start.element_id);
        }
    }
    let mut pending = vec![root];
    let mut seen = HashSet::new();
    while let Some(id) = pending.pop() {
        if seen.insert(id)
            && let Some(neighbors) = adjacent.get(id)
        {
            pending.extend(neighbors.iter().copied());
        }
    }
    seen
}

/// Scan the free intervals in order. Prefer the positive side on a tie.
fn nearest_start(ideal: f64, span: f64, mut occupied: Vec<[f64; 2]>) -> Result<f64> {
    occupied.sort_unstable_by(|a, b| a[0].total_cmp(&b[0]));
    let mut edge = f64::NEG_INFINITY;
    let mut best = f64::INFINITY;
    occupied.push([f64::INFINITY; 2]);
    for [start, end] in occupied {
        let last = start - span;
        if edge <= last {
            let candidate = ideal.clamp(edge, last);
            if (candidate - ideal).abs() <= (best - ideal).abs() {
                best = candidate;
            }
        }
        edge = edge.max(end);
    }
    ensure!(best.is_finite(), "Cannot fit a branch in this drawing");
    Ok(best)
}

cloud_terrastodon_registry::register_thing!(CanvasBranchDirection);
