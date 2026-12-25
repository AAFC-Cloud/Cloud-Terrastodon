use super::canvas_change::CanvasChange;
use super::canvas_editor::CanvasEditor;
use super::canvas_tool::CanvasTool;
use super::canvas_worker::CanvasWorker;
use cloud_terrastodon_excalidraw::CanvasAction;
use cloud_terrastodon_excalidraw::CanvasElementKind;
use cloud_terrastodon_excalidraw::CanvasIcon;
use cloud_terrastodon_excalidraw::CanvasImageMime;
use eframe::egui::Button;
use eframe::egui::Image;
use eframe::egui::Key;
use eframe::egui::KeyboardShortcut;
use eframe::egui::Modal;
use eframe::egui::Modifiers;
use eframe::egui::RichText;
use eframe::egui::ScrollArea;
use eframe::egui::TextEdit;
use eframe::egui::Ui;
use eframe::egui::Vec2;
use std::path::PathBuf;

pub(super) enum CanvasDialog {
    Text {
        at: [f64; 2],
        edit: bool,
        value: String,
    },
    Label {
        value: String,
        original: String,
    },
    Reference {
        at: [f64; 2],
        address: String,
    },
    Image {
        at: [f64; 2],
        path: String,
    },
    Icons {
        at: [f64; 2],
        query: String,
        items: Vec<CanvasIcon>,
        selected: usize,
    },
}

impl CanvasEditor {
    pub fn choose(&mut self, tool: CanvasTool) {
        if self.gesture.is_some() || self.conflict.is_some() {
            return;
        }
        if tool == CanvasTool::Draw(CanvasElementKind::Arrow) && self.tool == tool {
            self.curved = !self.curved;
            return;
        }
        if !self.path.is_empty() {
            self.end_path(true);
        }
        if tool == CanvasTool::Draw(CanvasElementKind::Image) {
            self.dialog = Some(CanvasDialog::Image {
                at: self.doc.viewport.center,
                path: String::new(),
            });
            self.focus = true;
            return;
        }
        self.tool = tool;
        self.focus = true;
    }

    pub fn icons(&mut self, at: [f64; 2]) {
        if !self.ready_for_transfer() {
            return;
        }
        match CanvasIcon::search("") {
            Ok(items) => {
                self.dialog = Some(CanvasDialog::Icons {
                    at,
                    query: String::new(),
                    items,
                    selected: 0,
                });
                self.focus = true;
            }
            Err(e) => self.error = Some(format!("{e:#}")),
        }
    }

    pub fn text(&mut self, at: [f64; 2], edit: bool) {
        let value = if edit {
            self.doc
                .selected()
                .and_then(|e| e.text.clone())
                .unwrap_or_default()
        } else {
            String::new()
        };
        self.dialog = Some(CanvasDialog::Text { at, edit, value });
        self.focus = true;
    }

    pub fn edit_text(&mut self, at: [f64; 2]) -> bool {
        if self.busy || self.conflict.is_some() {
            return false;
        }
        let Some(owner) = self.doc.selected() else {
            return false;
        };
        if owner.can_label() {
            let item = self.doc.drawing().label_for(&owner.id);
            if item.is_some_and(|e| e.locked) {
                self.error = Some("The label is locked".into());
                return true;
            }
            let original = item
                .and_then(|e| e.label.as_ref())
                .map(|label| label.original.clone())
                .unwrap_or_default();
            self.dialog = Some(CanvasDialog::Label {
                value: original.clone(),
                original,
            });
            self.focus = true;
        } else if owner.can_edit_text() {
            self.text(at, true);
        } else {
            return false;
        }
        true
    }

    pub fn dialog_ui(&mut self, ui: &mut Ui, worker: &CanvasWorker) {
        let Some(mut dialog) = self.dialog.take() else {
            return;
        };
        let mut apply = false;
        let mut cancel = false;
        let response =
            Modal::new(ui.id().with(("canvas-dialog", self.summary.id))).show(ui.ctx(), |ui| {
                ui.set_width((ui.ctx().content_rect().width() - 64.).clamp(210., 408.));
                let editing = matches!(&dialog, CanvasDialog::Text { edit: true, .. });
                let caption = editing && self.doc.selected().is_some_and(|item| item.has_json_caption());
                let card = editing && self.doc.selected().is_some_and(|item| item.card.is_some());
                let title = match &dialog {
                    CanvasDialog::Text { .. } if caption => "Edit caption",
                    CanvasDialog::Icons { .. } => "Insert icon",
                    CanvasDialog::Image { .. } => "Insert image",
                    CanvasDialog::Label { original, .. } if original.is_empty() => "Add label",
                    CanvasDialog::Label { .. } => "Edit label",
                    CanvasDialog::Text { edit: true, .. } => "Edit text",
                    CanvasDialog::Text { .. } => "Add text",
                    CanvasDialog::Reference { .. } => "Insert resource reference",
                };
                ui.heading(title);
                ui.add_space(6.);
                let queued = matches!(
                    dialog,
                    CanvasDialog::Image { .. } | CanvasDialog::Icons { .. }
                );
                let can_submit = self.conflict.is_none() && (!self.busy || queued);
                if !can_submit {
                    ui.weak("Finish the pending operation before applying this change.");
                }
                let ready;
                let field = match &mut dialog {
                    CanvasDialog::Text { value, .. } | CanvasDialog::Label { value, .. } => {
                        ui.weak("Enter to save · Shift+Enter for a new line");
                        let r = ui.add(
                            TextEdit::multiline(value)
                                .desired_width(f32::INFINITY)
                                .desired_rows(3)
                                .return_key(KeyboardShortcut::new(Modifiers::SHIFT, Key::Enter)),
                        );
                        ready = !value.trim().is_empty() || card || (caption && value.is_empty());
                        r
                    }
                    CanvasDialog::Reference { address, .. } => {
                        ui.weak("Paste a CT address. The reference is never executed.");
                        let r = ui.add(
                            TextEdit::singleline(address)
                                .desired_width(f32::INFINITY)
                                .hint_text("ct excalidraw list"),
                        );
                        ready = !address.trim().is_empty();
                        r
                    }
                    CanvasDialog::Image { path, .. } => {
                        ui.weak(format!("Drop {} files, or paste a screenshot with Ctrl+V. Animations show a still frame.", CanvasImageMime::RASTERS));
                        let r = ui.add(
                            TextEdit::singleline(path)
                                .desired_width(f32::INFINITY)
                                .hint_text("Image path"),
                        );
                        ready = !path.trim().is_empty();
                        r
                    }
                    CanvasDialog::Icons {
                        query,
                        items,
                        selected,
                        ..
                    } => {
                        let r = ui.add(
                            TextEdit::singleline(query)
                                .desired_width(f32::INFINITY)
                                .hint_text("Search by name or category"),
                        );
                        if r.changed() {
                            match CanvasIcon::search(query) {
                                Ok(matches) => *items = matches,
                                Err(e) => self.error = Some(format!("{e:#}")),
                            }
                            *selected = 0;
                        }
                        let up = ui.input(|i| i.key_pressed(Key::ArrowUp));
                        let down = ui.input(|i| i.key_pressed(Key::ArrowDown));
                        if up {
                            *selected = selected.saturating_sub(1);
                        }
                        if down {
                            *selected = (*selected + 1).min(items.len().saturating_sub(1));
                        }
                        ready = !items.is_empty();
                        if !ready {
                            ui.weak("No matching icons");
                        }
                        ui.add_space(4.);
                        ScrollArea::vertical()
                            .max_height((ui.ctx().content_rect().height() * 0.46).min(330.))
                            .show(ui, |ui| {
                                for (index, icon) in items.iter().enumerate() {
                                    let response = ui
                                        .horizontal(|ui| {
                                            if let Ok(svg) = CanvasIcon::svg(&icon.key) {
                                                ui.add(
                                                    Image::from_bytes(
                                                        format!("bytes://ct-icon-{}.svg", icon.key),
                                                        svg.as_bytes(),
                                                    )
                                                    .fit_to_exact_size(Vec2::splat(23.)),
                                                );
                                            }
                                            let button =
                                                Button::selectable(index == *selected, &icon.name);
                                            let response = ui.add_sized(
                                                [ui.available_width() * 0.65, 28.],
                                                button,
                                            );
                                            ui.label(RichText::new(&icon.category).weak().small());
                                            response
                                        })
                                        .inner;
                                    if (r.changed() || up || down) && index == *selected {
                                        response.scroll_to_me(None);
                                    }
                                    if response.clicked() {
                                        *selected = index;
                                        apply = true;
                                    }
                                }
                            });
                        r
                    }
                };
                if self.focus {
                    field.request_focus();
                    self.focus = false;
                } else if ui.input(|i| i.key_pressed(Key::Enter) && !i.modifiers.shift) {
                    apply = ready;
                }
                ui.add_space(10.);
                ui.horizontal(|ui| {
                    apply |= ui.add_enabled(ready && can_submit, Button::new(title)).clicked();
                    apply &= can_submit;
                    cancel = ui.button("Cancel").clicked();
                });
            });
        if response.should_close() || cancel {
            self.focus = true;
            return;
        }
        if !apply {
            self.dialog = Some(dialog);
            return;
        }
        match dialog {
            CanvasDialog::Label { value, .. } => self.act(CanvasAction::Label { text: value }),
            CanvasDialog::Text { at, edit, value } => self.act(if edit {
                CanvasAction::SetText { text: value }
            } else {
                CanvasAction::Text { at, text: value }
            }),
            CanvasDialog::Image { at, path } => self.image_files(
                worker,
                self.doc.viewport,
                at,
                vec![PathBuf::from(path.trim().trim_matches('"'))],
            ),
            CanvasDialog::Reference { at, address } => self.act(CanvasAction::Reference {
                at,
                address: address.trim().to_owned(),
            }),
            CanvasDialog::Icons {
                at,
                items,
                selected,
                ..
            } => {
                if let Some(icon) = items.get(selected) {
                    self.special(CanvasChange::Icon(icon.key.clone(), at));
                }
            }
        }
        if !self.locked {
            self.tool = CanvasTool::Select;
        }
        self.focus = true;
    }
}
