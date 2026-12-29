use super::canvas_crop_handle::CanvasCropHandle;
use super::canvas_editor::CanvasEditor;
use super::canvas_gesture::CanvasGesture;
use super::canvas_painter::CanvasPainter;
use super::canvas_resize_handle::CanvasResizeHandle;
use super::canvas_tool::CanvasTool;
use crate::portal_tab_open::PortalTabOpen;
use cloud_terrastodon_excalidraw::CanvasAction;
use cloud_terrastodon_excalidraw::CanvasElementKind;
use cloud_terrastodon_excalidraw::CanvasRect;
use eframe::egui::CursorIcon;
use eframe::egui::Id;
use eframe::egui::Key;
use eframe::egui::Modifiers;
use eframe::egui::PointerButton;
use eframe::egui::Pos2;
use eframe::egui::Response;
use eframe::egui::Ui;
use eframe::egui::Vec2;
use std::collections::HashSet;

impl CanvasEditor {
    pub fn pointer(&mut self, ui: &Ui, response: &Response, surface: &mut CanvasPainter) {
        if self.dialog.is_some() || self.conflict.is_some() {
            return;
        }
        if !ui.input(|i| i.focused) {
            self.gesture = None;
            return;
        }
        let Some(pos) = ui.input(|i| i.pointer.interact_pos()) else {
            self.gesture = None;
            return;
        };
        if let Some(gesture) = self.gesture.as_ref() {
            let button = gesture.button();
            if ui.input(|i| !i.pointer.button_down(button) && !i.pointer.button_released(button)) {
                self.gesture = None;
            }
        }
        let over = response.contains_pointer() && surface.area.contains(pos);
        if over
            && self.gesture.is_none()
            && self.can_start_input()
            && ui.input(|i| i.pointer.secondary_clicked())
        {
            let at = surface.world(pos);
            if let Some(item) = self.doc.drawing().hit(at, surface.view.zoom)
                && !item.locked
                && item.can_edit_reference()
            {
                self.act(CanvasAction::Select {
                    ids: vec![item.id.clone()],
                });
                self.edit_text(at);
                return;
            }
        }
        let (primary, middle, space, m, scroll, zoom) = ui.input(|i| {
            (
                i.pointer.primary_pressed(),
                i.pointer.button_pressed(PointerButton::Middle),
                i.key_down(Key::Space),
                i.modifiers,
                i.smooth_scroll_delta(),
                i.zoom_delta(),
            )
        });
        if over {
            let cursor = match (&self.gesture, self.tool) {
                (Some(CanvasGesture::Pan { .. }), _) => CursorIcon::Grabbing,
                (_, CanvasTool::Hand) => CursorIcon::Grab,
                _ if space => CursorIcon::Grab,
                _ if self.busy => CursorIcon::Wait,
                (Some(CanvasGesture::Bend { .. } | CanvasGesture::Vertex { .. }), _) => {
                    CursorIcon::Grabbing
                }
                (Some(CanvasGesture::Crop(drag)), _) => {
                    self.doc.selected().map_or(CursorIcon::Default, |item| {
                        match drag.handle.cursor(item) {
                            CursorIcon::Grab => CursorIcon::Grabbing,
                            other => other,
                        }
                    })
                }
                _ if self.crop.is_some() => self
                    .doc
                    .selected()
                    .and_then(|item| {
                        CanvasCropHandle::at(surface, item, pos).map(|h| h.cursor(item))
                    })
                    .unwrap_or(CursorIcon::Default),
                (Some(CanvasGesture::Move { .. }), _) => CursorIcon::Move,
                (Some(CanvasGesture::Resize { handle, .. }), _) => handle.cursor(),
                (_, CanvasTool::Draw(CanvasElementKind::Text)) => CursorIcon::Text,
                (_, CanvasTool::Select) => self
                    .doc
                    .selected()
                    .and_then(|item| CanvasResizeHandle::at(surface, item, pos))
                    .map_or(CursorIcon::Default, CanvasResizeHandle::cursor),
                _ => CursorIcon::Crosshair,
            };
            ui.ctx().set_cursor_icon(cursor);
            if self.gesture.is_none() {
                if zoom != 1. {
                    self.zoom(f64::from(zoom), Some(surface.local(pos)));
                } else if scroll != Vec2::ZERO {
                    let mut view = self.doc.viewport;
                    view.center[0] -= f64::from(scroll.x) / view.zoom;
                    view.center[1] -= f64::from(scroll.y) / view.zoom;
                    self.view(view);
                }
            }
        }
        // Wheel input and a press can arrive in the same frame. Hit-test
        // against the view we are about to paint, including keyboard zoom.
        surface.view = self.doc.viewport;
        if over && self.gesture.is_none() && (primary || middle) {
            response.request_focus();
            let origin = ui.input(|i| i.pointer.press_origin()).unwrap_or(pos);
            if middle || space || self.tool == CanvasTool::Hand {
                self.gesture = Some(CanvasGesture::Pan {
                    button: if middle {
                        PointerButton::Middle
                    } else {
                        PointerButton::Primary
                    },
                    origin,
                    view: self.doc.viewport,
                });
            } else if !self.busy && self.conflict.is_none() {
                if self.crop.is_some() {
                    self.crop_press(surface, origin);
                } else {
                    self.begin(surface, origin, m);
                }
            }
        }
        let at = surface.world(pos);
        if let Some(gesture) = self.gesture.as_mut() {
            match gesture {
                CanvasGesture::Pan { origin, view, .. } => {
                    let d = pos - *origin;
                    let mut next = *view;
                    next.center[0] -= f64::from(d.x) / view.zoom;
                    next.center[1] -= f64::from(d.y) / view.zoom;
                    self.view(next);
                }
                CanvasGesture::Draw {
                    kind,
                    start,
                    end,
                    centered,
                } => {
                    *centered = m.alt && kind.is_shape();
                    *end = if m.shift {
                        constrain(*start, at, kind.is_path())
                    } else {
                        at
                    };
                }
                CanvasGesture::Pencil(points) => {
                    if points
                        .last()
                        .is_none_or(|&last| surface.pos(last).distance(pos) > 1.25)
                    {
                        points.push(at);
                    }
                }
                CanvasGesture::Move {
                    start,
                    delta,
                    integer,
                    ..
                } => {
                    *delta = [at[0] - start[0], at[1] - start[1]];
                    if *integer {
                        *delta = delta.map(f64::round);
                    }
                    if m.shift {
                        delta[usize::from(delta[0].abs() > delta[1].abs())] = 0.;
                    }
                }
                CanvasGesture::Text { .. } | CanvasGesture::Branch { .. } => {}
                CanvasGesture::Box { end, .. } => *end = at,
                CanvasGesture::Bend {
                    origin, at: point, ..
                } => {
                    // A click on a midpoint can still edit the label. Start
                    // inserting only once the pointer has cleared the handle.
                    let distance = origin.distance(pos);
                    if distance <= 2. {
                        *point = None;
                    } else if point.is_some() || distance >= 10. {
                        *point = Some(at);
                    }
                }
                CanvasGesture::Vertex {
                    origin,
                    at: point,
                    bind,
                    ..
                } => {
                    if origin.distance(pos) > 2. {
                        *point = Some(at);
                    } else {
                        *point = None;
                    }
                    *bind = !m.command && !m.ctrl;
                }
                CanvasGesture::Crop(drag) => {
                    if let Some(item) = self.doc.selected()
                        && let Err(error) = drag.update(surface, item, pos, m)
                    {
                        self.error = Some(format!("{error:#}"));
                    }
                }
                CanvasGesture::Resize {
                    origin,
                    handle,
                    bounds,
                } => {
                    if let Some(item) = self.doc.selected() {
                        *bounds = match handle.resize(&self.doc, item, pos - *origin, m) {
                            Ok(bounds) => bounds,
                            Err(error) => {
                                self.error = Some(format!("{error:#}"));
                                item.bounds
                            }
                        };
                    }
                }
                CanvasGesture::Erase(ids) => {
                    if let Some(item) = self.doc.drawing().hit(at, surface.view.zoom)
                        && !ids.contains(&item.id)
                    {
                        ids.push(item.id.clone());
                    }
                }
            }
        }
        if self
            .gesture
            .as_ref()
            .is_some_and(|gesture| ui.input(|i| i.pointer.button_released(gesture.button())))
            && let Some(gesture) = self.gesture.take()
        {
            let double = self.double_click(ui, response, &gesture, pos);
            self.release(surface, gesture, at, double, m);
        }
    }

    /// Count pairs within this canvas and target. A fast click elsewhere
    /// can turn a pair into an egui triple click, or make an unrelated
    /// second click look like a request to edit the item.
    fn double_click(
        &self,
        ui: &Ui,
        response: &Response,
        gesture: &CanvasGesture,
        pos: Pos2,
    ) -> bool {
        let key = response.id.with(("canvas-primary-click", self.summary.id));
        let last = ui.data_mut(|d| d.remove_temp::<(Option<Id>, Pos2, f64)>(key));
        let target = match gesture {
            CanvasGesture::Move { target, .. } => Some(response.id.with(target)),
            CanvasGesture::Box { .. } => None,
            CanvasGesture::Crop(drag) => {
                let Some(mode) = &self.crop else {
                    return false;
                };
                if drag.preview.is_some() {
                    return false;
                }
                Some(response.id.with((&mode.id, drag.handle)))
            }
            _ => return ui.input(|i| i.pointer.button_double_clicked(PointerButton::Primary)),
        };
        let Some(now) = ui.input(|i| {
            (i.pointer.primary_clicked()
                && (!i.modifiers.alt || matches!(gesture, CanvasGesture::Crop(_)))
                && !i.modifiers.shift
                && !i.modifiers.command
                && !i.modifiers.ctrl)
                .then_some(i.time)
        }) else {
            return false;
        };
        let (delay, distance) = ui.ctx().options(|o| {
            (
                o.input_options.max_double_click_delay,
                o.input_options.max_click_dist,
            )
        });
        if last.is_some_and(|(id, point, time)| {
            id == target && now - time < delay && point.distance(pos) < distance
        }) {
            return true;
        }
        ui.data_mut(|d| d.insert_temp(key, (target, pos, now)));
        false
    }

    fn begin(&mut self, surface: &CanvasPainter, pos: Pos2, m: Modifiers) {
        self.clear_bend();
        let at = surface.world(pos);
        match self.tool {
            CanvasTool::Select => {
                if let Some(item) = self.doc.selected()
                    && item.angle == 0.
                {
                    if item.kind.is_path() {
                        if !m.alt && !m.shift && !item.fixed_route {
                            if let Some(index) = handle_at(pos, surface.vertices(item)) {
                                self.gesture = Some(CanvasGesture::Vertex {
                                    index,
                                    origin: pos,
                                    at: None,
                                    bind: !m.command && !m.ctrl,
                                });
                                return;
                            }
                            if let Some(index) = handle_at(pos, surface.midpoints(item)) {
                                self.gesture = Some(CanvasGesture::Bend {
                                    index,
                                    origin: pos,
                                    at: None,
                                });
                                return;
                            }
                        }
                    } else if let Some(handle) = CanvasResizeHandle::at(surface, item, pos) {
                        self.gesture = Some(CanvasGesture::Resize {
                            origin: pos,
                            handle,
                            bounds: item.bounds,
                        });
                        return;
                    }
                }
                if let Some(hit) = self.doc.drawing().hit(at, surface.view.zoom) {
                    let mut ids = self.doc.selection.clone();
                    let target = hit.id.clone();
                    let direct = m.command || m.ctrl;
                    let selected = ids.contains(&hit.id);
                    if m.shift || !selected || (direct && ids.len() > 1) {
                        let mut block = vec![hit.id.clone()];
                        if !direct && !hit.group_ids.is_empty() {
                            self.doc.drawing().include_groups(&mut block);
                        }
                        if m.shift && selected {
                            let remove = block.iter().collect::<HashSet<_>>();
                            ids.retain(|id| !remove.contains(id));
                            self.act(CanvasAction::Select { ids });
                            return;
                        }
                        if m.shift {
                            let present = ids.iter().collect::<HashSet<_>>();
                            block.retain(|id| !present.contains(id));
                            ids.extend(block);
                        } else {
                            ids = block;
                        }
                        self.act(CanvasAction::Select { ids });
                    }
                    let targets = self.doc.selection.iter().cloned().collect::<HashSet<_>>();
                    self.gesture = Some(CanvasGesture::Move {
                        start: at,
                        delta: [0.; 2],
                        target,
                        copy: m.alt,
                        integer: self
                            .doc
                            .drawing()
                            .elements
                            .iter()
                            .any(|item| item.json_node.is_some() && targets.contains(&item.id)),
                        targets,
                        bounds: self.doc.drawing().selected_bounds(&self.doc.selection),
                    });
                } else {
                    if !m.shift {
                        self.act(CanvasAction::Select { ids: Vec::new() });
                    }
                    self.gesture = Some(CanvasGesture::Box {
                        start: at,
                        end: at,
                        extend: m.shift,
                    });
                }
            }
            CanvasTool::Draw(CanvasElementKind::Text) => {
                // Open on release so the click that chose the position cannot
                // take focus away from the newly opened text field.
                self.gesture = Some(CanvasGesture::Text { at, free: m.alt });
            }
            CanvasTool::Draw(CanvasElementKind::Freedraw) => {
                self.gesture = Some(CanvasGesture::Pencil(vec![at]))
            }
            CanvasTool::Draw(kind) => {
                let start = self.path.last().copied().unwrap_or(at);
                self.gesture = Some(CanvasGesture::Draw {
                    kind,
                    start,
                    end: at,
                    centered: false,
                });
            }
            CanvasTool::Erase => self.gesture = Some(CanvasGesture::Erase(Vec::new())),
            CanvasTool::Hand => {}
        }
    }

    fn release(
        &mut self,
        surface: &CanvasPainter,
        gesture: CanvasGesture,
        at: [f64; 2],
        double: bool,
        m: Modifiers,
    ) {
        let moved = |d: [f64; 2]| d[0].hypot(d[1]) * surface.view.zoom > 2.;
        match gesture {
            CanvasGesture::Pan { .. } | CanvasGesture::Branch { .. } => {}
            CanvasGesture::Text { at, free } => {
                if !free
                    && let Some(owner) = self.doc.drawing().hit(at, surface.view.zoom)
                    && (owner.can_label() || owner.can_edit_text() || owner.can_edit_reference())
                {
                    self.act(CanvasAction::Select {
                        ids: vec![owner.id.clone()],
                    });
                    self.edit_text(at);
                } else {
                    self.text(at, false);
                }
            }
            CanvasGesture::Draw {
                kind,
                start,
                end,
                centered,
            } => {
                let drag = moved([start[0] - end[0], start[1] - end[1]]);
                if kind.is_path() {
                    if self.path.is_empty() && drag {
                        self.add_path(kind, vec![start, end], !m.command && !m.ctrl);
                    } else if self.path.is_empty() {
                        self.path.push(start);
                    } else {
                        let last = surface.pos(start).distance(surface.pos(end)) <= 6.;
                        if !last {
                            self.path.push(end);
                        }
                        if double || last {
                            self.end_path(!m.command && !m.ctrl);
                        }
                    }
                } else if drag {
                    let bounds = CanvasGesture::shape_bounds(start, end, centered);
                    self.act(CanvasAction::Shape { kind, bounds });
                    self.after_draw();
                }
            }
            CanvasGesture::Pencil(mut points) => {
                if points.len() == 1 {
                    points.push([at[0] + 0.1, at[1] + 0.1]);
                }
                self.add_path(CanvasElementKind::Freedraw, points, false);
            }
            CanvasGesture::Move {
                delta,
                copy,
                target,
                ..
            } => {
                if moved(delta) {
                    self.act(if copy {
                        CanvasAction::Duplicate { delta }
                    } else {
                        CanvasAction::Move { delta }
                    });
                } else if double {
                    if self.doc.selection.len() > 1
                        && self
                            .doc
                            .drawing()
                            .element(&target)
                            .is_some_and(|hit| !hit.group_ids.is_empty())
                    {
                        self.act(CanvasAction::Select { ids: vec![target] });
                    } else if let Some(link) = self
                        .doc
                        .selected()
                        .and_then(|item| item.resource_address())
                        .and_then(super::canvas_resource_link::target)
                    {
                        self.link_request = Some(PortalTabOpen::Current(link));
                    } else if !self.start_crop() {
                        self.edit_text(at);
                    }
                }
            }
            CanvasGesture::Box { start, end, extend } => {
                if moved([start[0] - end[0], start[1] - end[1]]) {
                    self.act(CanvasAction::SelectArea {
                        bounds: CanvasRect::between(start, end),
                        extend,
                        individual: m.command || m.ctrl,
                    });
                } else if double && !m.shift {
                    self.text(at, false);
                }
            }
            CanvasGesture::Crop(drag) => {
                if let Some(item) = self.doc.selected()
                    && let Some(change) = drag.finish(item, double, m)
                {
                    self.act(change);
                }
            }
            CanvasGesture::Resize { bounds, .. } => {
                if bounds.width > 0.
                    && bounds.height > 0.
                    && self.doc.selected().is_some_and(|e| e.bounds != bounds)
                {
                    self.act(CanvasAction::Resize { bounds });
                }
            }
            CanvasGesture::Bend {
                index, at: point, ..
            } => {
                if let Some(at) = point {
                    self.act(CanvasAction::InsertPoint { index, at });
                } else if double && !m.shift && !m.alt {
                    self.edit_text(at);
                }
            }
            CanvasGesture::Vertex {
                index,
                at: point,
                bind,
                ..
            } => {
                if let Some(at) = point {
                    if self.doc.selected().and_then(|e| e.points.get(index)) != Some(&at) {
                        self.act(CanvasAction::SetPoint { index, at, bind });
                    }
                } else if double && !m.shift && !m.alt {
                    self.edit_text(at);
                } else {
                    self.select_bend(index);
                }
            }
            CanvasGesture::Erase(ids) => {
                if !ids.is_empty() {
                    self.actions(&[CanvasAction::Select { ids }, CanvasAction::Delete]);
                }
            }
        }
    }

    pub fn end_path(&mut self, bind: bool) {
        if self.busy || self.conflict.is_some() {
            return;
        }
        let points = std::mem::take(&mut self.path);
        if let CanvasTool::Draw(kind) = self.tool
            && points.len() >= 2
        {
            self.add_path(kind, points, bind);
        } else {
            self.after_draw();
        }
    }

    fn add_path(&mut self, kind: CanvasElementKind, points: Vec<[f64; 2]>, bind: bool) {
        self.act(CanvasAction::Path {
            kind,
            points,
            curved: self.curved && kind != CanvasElementKind::Freedraw,
            bind: bind && kind == CanvasElementKind::Arrow,
        });
        self.after_draw();
    }

    fn after_draw(&mut self) {
        if !self.locked && self.tool != CanvasTool::Draw(CanvasElementKind::Freedraw) {
            self.tool = CanvasTool::Select;
        }
    }
}

fn handle_at(pos: Pos2, handles: impl Iterator<Item = (usize, Pos2)>) -> Option<usize> {
    handles
        .map(|(index, p)| (index, p.distance(pos)))
        .filter(|(_, distance)| *distance <= 7.)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(index, _)| index)
}

fn constrain([x, y]: [f64; 2], p: [f64; 2], line: bool) -> [f64; 2] {
    let (dx, dy) = (p[0] - x, p[1] - y);
    if line {
        let step = std::f64::consts::FRAC_PI_4;
        let angle = (dy.atan2(dx) / step).round() * step;
        [
            x + dx.hypot(dy) * angle.cos(),
            y + dx.hypot(dy) * angle.sin(),
        ]
    } else {
        let side = dx.abs().max(dy.abs());
        [x + side * dx.signum(), y + side * dy.signum()]
    }
}
