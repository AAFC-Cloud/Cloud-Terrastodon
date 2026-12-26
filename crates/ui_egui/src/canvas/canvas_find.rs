use super::canvas_painter::CanvasPainter;
use cloud_terrastodon_excalidraw::CanvasAction;
use cloud_terrastodon_excalidraw::CanvasDocument;
use cloud_terrastodon_excalidraw::CanvasId;
use cloud_terrastodon_excalidraw::CanvasTextMatch;
use eframe::egui::Button;
use eframe::egui::Color32;
use eframe::egui::Event;
use eframe::egui::EventFilter;
use eframe::egui::FocusDirection;
use eframe::egui::Id;
use eframe::egui::Key;
use eframe::egui::PointerButton;
use eframe::egui::Stroke;
use eframe::egui::StrokeKind;
use eframe::egui::TextEdit;
use eframe::egui::Ui;
use eframe::egui::text::CCursor;
use eframe::egui::text::CCursorRange;

/// A find session belongs to one editor. Only the query survives eviction.
/// Recompute positions on text or geometry changes, never on pan or zoom.
#[derive(Default)]
pub(super) struct CanvasFind {
    pub open: bool,
    pub query: String,
    pub focusing: bool,
    dirty: bool,
    buttons: Option<[Id; 3]>,
    matches: Vec<CanvasTextMatch>,
    index: usize,
}

impl CanvasFind {
    pub fn activate(&mut self) {
        self.open = true;
        self.focusing = true;
        self.invalidate();
    }

    pub fn dismiss(&mut self) {
        self.open = false;
        self.focusing = false;
        self.matches.clear();
        self.buttons = None;
        self.index = 0;
    }

    pub fn restore(&mut self, query: String) {
        self.dismiss();
        self.open = true;
        self.query = query;
        self.invalidate();
    }

    pub fn invalidate(&mut self) {
        self.dirty = true;
    }

    fn refresh(&mut self, doc: &CanvasDocument, changed: bool) {
        if !changed && !self.dirty {
            return;
        }
        let matches = doc.find_text(&self.query);
        let prior = self.matches.get(self.index).filter(|_| !changed);
        let view = doc.viewport.bounds();
        self.index = prior
            .and_then(|current| matches.iter().position(|other| other.id == current.id))
            .or_else(|| matches.iter().position(|hit| view.intersects(hit.bounds)))
            .unwrap_or(0);
        self.matches = matches;
        self.dirty = false;
    }

    // Intercept navigation before the single-line editor can surrender
    // focus on Enter. Leave selection, clipboard and IME input to egui.
    fn navigation(&mut self, ui: &Ui, id: Id) -> (bool, isize) {
        let mut close = false;
        let mut step = 0;
        let (field, button) = ui.memory(|m| {
            let active =
                |key| m.has_focus(key) || (m.focused().is_none() && m.had_focus_last_frame(key));
            (
                active(id),
                self.buttons.is_some_and(|ids| ids.into_iter().any(active)),
            )
        });
        if field || button || self.focusing {
            let mut vertical = false;
            ui.input_mut(|input| {
                input.events.retain(|event| {
                    let Event::Key {
                        key,
                        pressed: true,
                        modifiers: m,
                        ..
                    } = event
                    else {
                        return true;
                    };
                    match key {
                        Key::F if (m.ctrl || m.command) && !m.alt && !m.shift => {
                            self.focusing = true
                        }
                        Key::Escape if !m.any() => close = true,
                        // Enter and Space activate a focused button in egui.
                        Key::Enter if m.shift_only() => step -= 1,
                        Key::Enter if button => return true,
                        Key::ArrowUp | Key::ArrowDown if !m.any() => {
                            vertical = true;
                            step += if *key == Key::ArrowUp { -1 } else { 1 };
                        }
                        Key::Enter if !m.any() => step += 1,
                        _ => return true,
                    }
                    false
                })
            });
            // egui applies the focus filter only after a full frame of
            // ownership. A vertical key immediately after Tab already
            // scheduled a focus move before we consumed the event.
            if vertical {
                ui.memory_mut(|m| m.move_focus(FocusDirection::None));
            }
        }
        if self.focusing && !close {
            let mut state = TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
            state.cursor.set_char_range(Some(CCursorRange::two(
                CCursor::new(0),
                CCursor::new(self.query.chars().count()),
            )));
            state.store(ui.ctx(), id);
            ui.memory_mut(|m| m.request_focus(id));
        }
        (close, step)
    }

    /// Return keyboard ownership and a possible camera action. The editor
    /// knows the actual viewport size only after the bar has been laid out.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        doc: &CanvasDocument,
        canvas: CanvasId,
    ) -> (bool, Option<CanvasAction>) {
        let id = ui.make_persistent_id(("canvas-find", canvas));
        let (mut close, mut step) = self.navigation(ui, id);
        let mut reveal = self.focusing && self.dirty;
        let mut typing = ui.memory(|m| m.has_focus(id));
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 5.;
            let field = ui.add(
                TextEdit::singleline(&mut self.query)
                    .event_filter(EventFilter {
                        tab: false,
                        horizontal_arrows: true,
                        vertical_arrows: true,
                        escape: true,
                    })
                    .id(id)
                    .hint_text("Find in drawing")
                    .desired_width((ui.available_width() - 182.).clamp(68., 330.)),
            );
            // A menu click lands outside the newly-created field. TextEdit
            // can surrender focus while handling that same click.
            if self.focusing && !field.has_focus() {
                field.request_focus();
            }
            self.focusing = false;
            typing |= field.has_focus();
            self.refresh(doc, field.changed());
            let count = self.matches.len();
            reveal |= field.changed();
            let previous = ui
                .add_enabled(count > 0, Button::new("↑"))
                .on_hover_text("Previous match (Shift+Enter or Up)");
            let next = ui
                .add_enabled(count > 0, Button::new("↓"))
                .on_hover_text("Next match (Enter or Down)");
            if previous.clicked() {
                step = -1;
            }
            if next.clicked() {
                step = 1;
            }
            if step != 0 && count > 0 {
                self.index = (self.index as isize + step).rem_euclid(count as isize) as usize;
                reveal = true;
                typing = true;
                if !field.has_focus()
                    && (previous.clicked_by(PointerButton::Primary)
                        || next.clicked_by(PointerButton::Primary))
                {
                    field.request_focus();
                }
            }
            let dismiss = ui.button("Close").on_hover_text("Close Find (Esc)");
            close |= dismiss.clicked();
            self.buttons = Some([previous.id, next.id, dismiss.id]);
            for button in [&previous, &next, &dismiss] {
                if button.has_focus() {
                    typing = true;
                    ui.memory_mut(|m| {
                        m.set_focus_lock_filter(
                            button.id,
                            EventFilter {
                                tab: false,
                                horizontal_arrows: false,
                                vertical_arrows: true,
                                escape: true,
                            },
                        )
                    });
                }
            }
            if let Some(current) = self.matches.get(self.index) {
                ui.label(format!("{} / {count}", self.index + 1))
                    .on_hover_ui(|ui| {
                        if current.occurrences > 1 {
                            ui.weak(format!(
                                "{} occurrences in this element",
                                current.occurrences
                            ));
                        }
                        ui.label(&current.text);
                    });
            } else if !self.query.trim().is_empty() {
                ui.weak("No matches");
            }
        });
        if close {
            self.dismiss();
            ui.ctx().request_repaint();
            return (true, None);
        }
        let action = self
            .matches
            .get(self.index)
            .filter(|_| reveal)
            .map(|hit| CanvasAction::Reveal { id: hit.id.clone() });
        (typing, action)
    }

    pub fn highlight(&self, surface: &CanvasPainter) {
        if !self.open || self.dirty {
            return;
        }
        let visible = surface.view.bounds();
        for (index, hit) in self.matches.iter().enumerate() {
            if !visible.intersects(hit.bounds) {
                continue;
            }
            let current = index == self.index;
            let rect = surface.rect(hit.bounds).expand(3.);
            let fill = Color32::from_rgba_unmultiplied(255, 210, 62, if current { 64 } else { 36 });
            let edge = if current {
                Stroke::new(2., Color32::from_rgb(196, 93, 10))
            } else {
                Stroke::new(1., Color32::from_rgb(227, 174, 19))
            };
            surface.paint.rect(rect, 4., fill, edge, StrokeKind::Inside);
        }
    }
}
