use super::canvas_change::CanvasChange;
use super::canvas_editor::CanvasEditor;
use super::canvas_painter::CanvasPainter;
use super::canvas_tool::CanvasTool;
use super::canvas_worker::CanvasWorker;
use crate::agent_chat::AgentChatAttachment;
use cloud_terrastodon_excalidraw::CanvasAction;
use cloud_terrastodon_excalidraw::CanvasHistoryAction;
use eframe::egui::Event;
use eframe::egui::Key;
use eframe::egui::Modifiers;
use eframe::egui::Response;
use eframe::egui::Ui;

impl CanvasEditor {
    pub fn keys(
        &mut self,
        ui: &Ui,
        response: &Response,
        surface: &CanvasPainter,
        worker: &CanvasWorker,
    ) {
        if !response.has_focus() || self.dialog.is_some() {
            return;
        }
        let target = ui
            .input(|i| i.pointer.hover_pos())
            .filter(|&p| surface.area.contains(p))
            .map_or(surface.view.center, |p| surface.world(p));
        // A selection can carry many source images. Transfer the clipboard
        // string to the worker instead of cloning every event in the frame.
        let events = ui.input_mut(|i| {
            i.events
                .iter_mut()
                .filter_map(|e| match e {
                    Event::Paste(text) => Some(Event::Paste(std::mem::take(text))),
                    Event::Copy | Event::Cut | Event::Key { .. } | Event::WindowFocused(false) => {
                        Some(e.clone())
                    }
                    _ => None,
                })
                .collect::<Vec<_>>()
        });
        // Some integrations deliver the command key and the resolved text in
        // the same frame, in either order. In that case never read the clipboard.
        let text_paste = events
            .iter()
            .any(|e| matches!(e, Event::Paste(text) if !text.trim().is_empty()));
        for event in events {
            match event {
                Event::Copy => self.copy_selection(false),
                Event::Cut => self.copy_selection(true),
                Event::Paste(text) if !text.trim().is_empty() => {
                    if !self.ready_for_transfer() {
                        self.marking_paste = true;
                        continue;
                    }
                    if self.busy
                        || text
                            .trim_start_matches('\u{feff}')
                            .trim_start()
                            .starts_with('{')
                    {
                        self.special(CanvasChange::PasteSelection(text, target));
                    } else {
                        self.act(CanvasAction::Text { at: target, text });
                    }
                    self.marking_paste = true;
                }
                Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    repeat,
                    ..
                } => {
                    if !repeat
                        || matches!(
                            key,
                            Key::ArrowLeft
                                | Key::ArrowRight
                                | Key::ArrowUp
                                | Key::ArrowDown
                                | Key::Minus
                                | Key::Plus
                                | Key::Equals
                        )
                    {
                        if key == Key::V {
                            if text_paste && (modifiers.command || modifiers.ctrl) {
                                ui.input_mut(|i| i.consume_key(modifiers, key));
                                continue;
                            }
                            self.marking_paste = false;
                        }
                        if self.key(key, modifiers, target, worker) {
                            ui.input_mut(|i| i.consume_key(modifiers, key));
                        }
                    }
                }
                Event::WindowFocused(false) => {
                    self.gesture = None;
                    self.marking_paste = false;
                }
                _ => {}
            }
        }
        // egui-winit eats Ctrl+V before it reaches the key handler. Only an
        // unmatched V release is routed here for an image-only clipboard.
        if AgentChatAttachment::take_paste_shortcut(ui, response.id) {
            if !self.marking_paste && !text_paste {
                self.paste(worker, target);
            }
            self.marking_paste = false;
        }
    }

    fn key(&mut self, key: Key, m: Modifiers, at: [f64; 2], worker: &CanvasWorker) -> bool {
        let cmd = m.command || m.ctrl;
        let step = if m.shift { 10. } else { 1. };
        match key {
            Key::Q if m.alt && !cmd => self.icons(at),
            _ if m.alt => return false,
            Key::Z if cmd && m.shift => self.history_action(CanvasHistoryAction::Redo),
            Key::Z if cmd => self.history_action(CanvasHistoryAction::Undo),
            Key::Y if cmd => self.history_action(CanvasHistoryAction::Redo),
            Key::C | Key::X if cmd && !m.shift && !self.doc.selection.is_empty() => {
                self.copy_selection(key == Key::X)
            }
            Key::A if cmd => self.act(CanvasAction::SelectAll),
            Key::D if cmd && !self.doc.selection.is_empty() => {
                self.act(CanvasAction::Duplicate { delta: [16., 16.] })
            }
            Key::V if cmd => {
                self.paste(worker, at);
                self.marking_paste = true;
            }
            Key::Equals | Key::Plus if cmd || m.shift => self.zoom(1.2, None),
            Key::Minus if cmd || m.shift => self.zoom(1. / 1.2, None),
            Key::Num0 if cmd || m.shift => self.zoom(1. / self.doc.viewport.zoom, None),
            Key::Enter if !self.path.is_empty() => self.end_path(!cmd),
            _ if cmd => return false,
            Key::Num1 if m.shift => self.act(CanvasAction::Fit {
                selection: false,
                zoom_in: false,
            }),
            Key::Num2 | Key::Num3 if m.shift => self.act(CanvasAction::Fit {
                selection: true,
                zoom_in: key == Key::Num3,
            }),
            Key::Escape => {
                if self.gesture.take().is_some() {
                    return true;
                }
                if !self.path.is_empty() {
                    self.end_path(true);
                    return true;
                }
                if self.tool == CanvasTool::Select {
                    self.act(CanvasAction::Select { ids: Vec::new() });
                }
                self.tool = CanvasTool::Select;
            }
            Key::Enter => return self.edit_text(at),
            Key::Delete | Key::Backspace if !self.path.is_empty() => {
                self.path.pop();
            }
            Key::Delete | Key::Backspace if !self.doc.selection.is_empty() => {
                self.act(CanvasAction::Delete)
            }
            Key::ArrowLeft | Key::ArrowRight | Key::ArrowUp | Key::ArrowDown
                if !self.doc.selection.is_empty() =>
            {
                let delta = match key {
                    Key::ArrowLeft => [-step, 0.],
                    Key::ArrowRight => [step, 0.],
                    Key::ArrowUp => [0., -step],
                    _ => [0., step],
                };
                self.act(CanvasAction::Move { delta });
            }
            Key::Q => self.locked = !self.locked,
            _ if !m.shift => {
                let Some(tool) = CanvasTool::shortcut(key) else {
                    return false;
                };
                self.choose(tool);
            }
            _ => return false,
        }
        true
    }
}
