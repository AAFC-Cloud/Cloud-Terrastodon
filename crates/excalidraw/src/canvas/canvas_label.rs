use super::CanvasDrawing;
use super::CanvasElement;
use super::CanvasElementKind;
use super::CanvasRect;
use super::CanvasScene;
use super::CanvasTextAlign;
use super::canvas_text_layout::CanvasTextLayout;
use crate::ExcalidrawElementId;
use crate::interactive_scene_fields::SceneFields;
use crate::interactive_scene_fields::deleted;
use crate::interactive_scene_fields::edit;
use crate::interactive_scene_fields::number;
use crate::interactive_scene_fields::set;
use crate::interactive_scene_fields::string;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use std::collections::HashMap;
use std::collections::HashSet;

/// A text element keeps its own ID, styling and original wording. Selecting
/// it picks its container. The owner keeps a reciprocal boundElements entry.
#[derive(Clone, Debug, Facet, PartialEq)]
pub struct CanvasLabel {
    pub container_id: ExcalidrawElementId,
    pub original: String,
    pub alignment: [CanvasTextAlign; 2],
    pub position: Option<f64>,
    pub on_arrow: bool,
}

impl CanvasLabel {
    pub(super) fn read(fields: &SceneFields) -> Option<Self> {
        let id = string(fields, "containerId")?;
        let original = string(fields, "originalText").or_else(|| string(fields, "text"))?;
        let horizontal = match string(fields, "textAlign").as_deref() {
            Some("left") => CanvasTextAlign::Start,
            Some("right") => CanvasTextAlign::End,
            _ => CanvasTextAlign::Center,
        };
        let vertical = match string(fields, "verticalAlign").as_deref() {
            Some("top") => CanvasTextAlign::Start,
            Some("bottom") => CanvasTextAlign::End,
            _ => CanvasTextAlign::Center,
        };
        Some(Self {
            container_id: ExcalidrawElementId(id),
            original,
            alignment: [horizontal, vertical],
            position: fields
                .get("labelPosition")
                .filter(|p| p.as_str() != "null")
                .and_then(|_| number(fields, "labelPosition"))
                .filter(|p| p.is_finite()),
            on_arrow: false,
        })
    }

    fn center(&self, container: &CanvasElement, label: CanvasRect) -> [f64; 2] {
        if container.kind == CanvasElementKind::Arrow {
            return arrow_anchor(container, self.position);
        }
        let b = container.bounds;
        let ratio = inset_ratio(container.kind);
        let inset = [b.width * ratio - 10., b.height * ratio - 10.];
        let [x, y] = b.center();
        let [u, v] = self.alignment.map(CanvasTextAlign::fraction);
        container.rotate(
            [
                x + (u - 0.5) * (inset[0] - label.width),
                y + (v - 0.5) * (inset[1] - label.height),
            ],
            false,
        )
    }
}

fn inset_ratio(kind: CanvasElementKind) -> f64 {
    match kind {
        CanvasElementKind::Ellipse => std::f64::consts::FRAC_1_SQRT_2,
        CanvasElementKind::Diamond => 0.5,
        _ => 1.,
    }
}

/// Use distance along the drawn curve for current Excalidraw files. Older
/// labels are attached to the middle vertex or the middle of the center span.
pub(super) fn arrow_anchor(arrow: &CanvasElement, position: Option<f64>) -> [f64; 2] {
    let path = arrow.path();
    let Some(&last) = path.last() else {
        return arrow.bounds.center();
    };
    let local = if let Some(t) = position {
        let distance = |p: &[[f64; 2]]| (p[1][0] - p[0][0]).hypot(p[1][1] - p[0][1]);
        let mut left = path.windows(2).map(distance).sum::<f64>() * t.clamp(0., 1.);
        let mut at = last;
        for pair in path.windows(2) {
            let length = distance(pair);
            if length > 0. && length >= left {
                at = std::array::from_fn(|i| {
                    pair[0][i] + (pair[1][i] - pair[0][i]) * (left / length)
                });
                break;
            }
            left -= length;
        }
        at
    } else {
        let middle = path.len() / 2;
        let a = path[(path.len() - 1) / 2];
        let b = path[middle];
        [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5]
    };
    arrow.rotate(local, false)
}

impl CanvasTextLayout {
    pub(super) fn for_container(
        kind: CanvasElementKind,
        mut bounds: CanvasRect,
        source: &str,
        font: f64,
        line: f64,
    ) -> Result<(Self, CanvasRect)> {
        let ratio = inset_ratio(kind);
        let width = if kind == CanvasElementKind::Arrow {
            (0.7 * bounds.width).max(font * 11.)
        } else {
            (ratio * bounds.width - 10.).max(font)
        };
        let layout = Self::measure(source, font, line, width)?;
        if kind.is_shape() {
            bounds.width = bounds.width.max((layout.width + 10.) / ratio);
            bounds.height = bounds.height.max((layout.height + 10.) / ratio);
        }
        bounds.validate()?;
        Ok((layout, bounds))
    }
}

impl CanvasElement {
    /// Only reflow a pasted label if its current lines cannot fit. A
    /// translated or imported layout can contain intentional custom insets.
    pub(super) fn label_overflows(&self, owner: &Self) -> bool {
        let ratio = inset_ratio(owner.kind);
        owner.kind.is_shape()
            && (self.bounds.width + 10. > owner.bounds.width * ratio + 1e-6
                || self.bounds.height + 10. > owner.bounds.height * ratio + 1e-6)
    }

    pub fn can_label(&self) -> bool {
        (self.kind.is_shape() || self.kind == CanvasElementKind::Arrow)
            && !self.has_json_caption()
            && self.text.is_none()
    }

    pub fn selection_id(&self) -> &ExcalidrawElementId {
        self.label
            .as_ref()
            .map_or(&self.id, |label| &label.container_id)
    }

    pub(super) fn place_label(&mut self, owner: &Self) {
        if let Some(label) = &mut self.label {
            label.on_arrow = owner.kind == CanvasElementKind::Arrow;
            let [x, y] = label.center(owner, self.bounds);
            self.bounds.x = x - self.bounds.width * 0.5;
            self.bounds.y = y - self.bounds.height * 0.5;
            self.angle = if label.on_arrow { 0. } else { owner.angle };
        }
    }

    /// Share preview and saved geometry. Moving a shape alone preserves
    /// any original inset, even for an imported left-aligned label.
    pub fn follow_container(&self, old: &Self, new: &Self) -> Result<Self> {
        let mut next = self.clone();
        let Some(label) = &self.label else {
            return Ok(next);
        };
        let before = old.bounds;
        let after = new.bounds;
        if before.width == after.width && before.height == after.height && old.kind.is_shape() {
            next.bounds = self
                .bounds
                .translated([after.x - before.x, after.y - before.y]);
            return Ok(next);
        }
        if before.width != after.width {
            let (layout, _) = CanvasTextLayout::for_container(
                new.kind,
                after,
                &label.original,
                self.font_size,
                self.line_height,
            )?;
            next.bounds.width = layout.width;
            next.bounds.height = layout.height;
            next.text = Some(layout.text);
        }
        next.place_label(new);
        Ok(next)
    }

    pub(super) fn write_label(&self, fields: &mut SceneFields) -> Result<()> {
        self.bounds.validate()?;
        set(fields, "x", &self.bounds.x)?;
        set(fields, "y", &self.bounds.y)?;
        set(fields, "width", &self.bounds.width)?;
        set(fields, "height", &self.bounds.height)?;
        set(fields, "angle", &self.angle)?;
        set(fields, "text", &self.text)
    }
}

impl CanvasDrawing {
    pub fn label_for(&self, id: &ExcalidrawElementId) -> Option<&CanvasElement> {
        self.elements.iter().find(|e| {
            e.label
                .as_ref()
                .is_some_and(|label| label.container_id == *id)
        })
    }

    pub fn fit_label(&self, owner: &CanvasElement, proposed: CanvasRect) -> Result<CanvasRect> {
        if let Some(item) = self.label_for(&owner.id)
            && let Some(label) = &item.label
        {
            let (_, bounds) = CanvasTextLayout::for_container(
                owner.kind,
                proposed,
                &label.original,
                item.font_size,
                item.line_height,
            )?;
            return Ok(bounds);
        }
        Ok(proposed)
    }

    /// Projection-only validation. Never repair an unsupported imported
    /// relationship or rewrite stale arrow label coordinates on import.
    pub(super) fn resolve_labels(&mut self) {
        if !self.elements.iter().any(|e| e.label.is_some()) {
            return;
        }
        let owners = self
            .elements
            .iter()
            .enumerate()
            .filter(|(_, e)| e.can_label())
            .map(|(i, e)| (e.id.clone(), i))
            .collect::<HashMap<_, _>>();
        let mut used = HashSet::new();
        for i in 0..self.elements.len() {
            let Some(label) = &self.elements[i].label else {
                continue;
            };
            let Some(&j) = owners
                .get(&label.container_id)
                .filter(|&&index| used.insert(index))
            else {
                self.warnings.push(format!("Text {} has an unsupported or ambiguous container. Its original fields are retained.", self.elements[i].id.0));
                self.elements[i].label = None;
                continue;
            };
            if self.elements[j].kind == CanvasElementKind::Arrow {
                let mut item = self.elements[i].clone();
                item.place_label(&self.elements[j]);
                self.elements[i] = item;
            }
        }
    }

    pub(super) fn move_labels(&mut self, before: &Self, scene: &mut CanvasScene) -> Result<()> {
        if !self.elements.iter().any(|e| e.label.is_some()) {
            return Ok(());
        }
        let old = before
            .elements
            .iter()
            .filter(|e| e.can_label())
            .map(|e| (&e.id, e))
            .collect::<HashMap<_, _>>();
        let owners = self
            .elements
            .iter()
            .enumerate()
            .filter(|(_, e)| e.can_label())
            .map(|(i, e)| (e.id.clone(), i))
            .collect::<HashMap<_, _>>();
        for (i, fields) in scene
            .elements
            .iter_mut()
            .filter(|f| !deleted(f))
            .enumerate()
        {
            let item = &self.elements[i];
            let Some(label) = &item.label else { continue };
            let Some(&was) = old.get(&label.container_id) else {
                continue;
            };
            let Some(&index) = owners.get(&label.container_id) else {
                continue;
            };
            let now = &self.elements[index];
            if was.bounds == now.bounds && was.points == now.points && was.rounded == now.rounded {
                continue;
            }
            ensure!(
                !item.locked,
                "Unlock the attached label before moving its container"
            );
            let next = item.follow_container(was, now)?;
            edit(fields, |row| next.write_label(row))?;
            self.elements[i] = next;
        }
        Ok(())
    }
}

cloud_terrastodon_registry::register_thing!(CanvasLabel);
