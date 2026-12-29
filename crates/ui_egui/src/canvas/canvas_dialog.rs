use super::canvas_change::CanvasChange;
use super::canvas_editor::CanvasEditor;
use super::canvas_painter::CanvasPainter;
use super::canvas_shortcut::CanvasShortcut;
use super::canvas_tool::CanvasTool;
use super::canvas_worker::CanvasWorker;
use cloud_terrastodon_excalidraw::CanvasAction;
use cloud_terrastodon_excalidraw::CanvasElementKind;
use cloud_terrastodon_excalidraw::CanvasIcon;
use cloud_terrastodon_excalidraw::CanvasIconKey;
use cloud_terrastodon_excalidraw::CanvasImageMime;
use cloud_terrastodon_excalidraw::CanvasResourceAddress;
use cloud_terrastodon_excalidraw::CanvasTitle;
use cloud_terrastodon_ui_shell::reflected_table::ReflectedTable;
use cloud_terrastodon_ui_shell::reflected_table_column::ReflectedTableColumn;
use cloud_terrastodon_ui_shell::reflected_value::ReflectedValue;
use eframe::egui::Button;
use eframe::egui::Event;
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
use eframe::egui::text::CCursor;
use eframe::egui::text::CCursorRange;
use std::path::PathBuf;

pub(super) enum CanvasDialog {
    Shortcuts {
        query: String,
        items: Vec<CanvasShortcut>,
    },
    Rename {
        value: String,
    },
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
        original: Option<String>,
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

fn icon_preview(ui: &mut Ui, cell: ReflectedValue<'_>) {
    let Some(key) = cell.get::<CanvasIconKey>() else {
        return;
    };
    match key.artwork() {
        Ok((mime, bytes)) => {
            let extension = if mime == CanvasImageMime::Svg {
                "svg"
            } else {
                "png"
            };
            ui.add(
                Image::from_bytes(format!("bytes://ct-icon-{key}.{extension}"), bytes)
                    .fit_to_exact_size(Vec2::splat(23.)),
            )
            .on_hover_text(key.to_string());
        }
        Err(error) => {
            ui.label(RichText::new("Unavailable").color(ui.visuals().error_fg_color))
                .on_hover_text(format!("{error:#}"));
        }
    }
}

fn image_path(input: &str) -> &str {
    input.trim().trim_matches('"').trim()
}

impl CanvasEditor {
    pub fn choose(&mut self, tool: CanvasTool) {
        if self.gesture.is_some() || self.conflict.is_some() {
            return;
        }
        self.clear_bend();
        self.crop = None;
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
        } else if owner.can_edit_reference()
            && let Some(address) = owner.resource_address()
        {
            self.dialog = Some(CanvasDialog::Reference {
                at,
                address: address.to_owned(),
                original: Some(address.to_owned()),
            });
            self.focus = true;
        } else if owner.can_edit_text() {
            self.text(at, true);
        } else {
            return false;
        }
        true
    }

    pub fn shortcuts(&mut self) {
        if self.gesture.is_none() && self.dialog.is_none() {
            self.dialog = Some(CanvasDialog::Shortcuts {
                query: String::new(),
                items: CanvasShortcut::search(""),
            });
            self.focus = true;
        }
    }

    pub fn dialog_ui(&mut self, ui: &mut Ui, worker: &CanvasWorker) {
        let Some(mut dialog) = self.dialog.take() else {
            return;
        };
        let shortcuts = matches!(dialog, CanvasDialog::Shortcuts { .. });
        // Once the guide is open, printable keys (including '?') belong
        // to its search field. Escape and Close return to the drawing.
        let mut apply = false;
        let mut rename = None;
        let mut chosen_icon = None;
        let mut cancel = false;
        let response =
            Modal::new(ui.id().with(("canvas-dialog", self.summary.id))).show(ui.ctx(), |ui| {
                let width = if shortcuts || matches!(dialog, CanvasDialog::Icons { .. }) {
                    512.
                } else {
                    408.
                };
                ui.set_width((ui.ctx().content_rect().width() - 64.).clamp(210., width));
                let editing = matches!(&dialog, CanvasDialog::Text { edit: true, .. });
                let caption = editing && self.doc.selected().is_some_and(|item| item.has_json_caption());
                let text_card = editing && self.doc.selected().is_some_and(|item| item.json_node.is_some() && !item.has_json_caption());
                let existing_label = matches!(&dialog, CanvasDialog::Label { original, .. } if !original.is_empty());
                let title = match &dialog {
                    CanvasDialog::Text { .. } if caption => "Edit caption",
                    CanvasDialog::Shortcuts { .. } => "Keyboard shortcuts",
                    CanvasDialog::Rename { .. } => "Rename drawing",
                    CanvasDialog::Icons { .. } => "Insert icon",
                    CanvasDialog::Image { .. } => "Insert image",
                    CanvasDialog::Label { original, .. } if original.is_empty() => "Add label",
                    CanvasDialog::Label { .. } => "Edit label",
                    CanvasDialog::Text { edit: true, .. } => "Edit text",
                    CanvasDialog::Text { .. } => "Add text",
                    CanvasDialog::Reference { original: Some(_), .. } => "Edit resource reference",
                    CanvasDialog::Reference { .. } => "Insert resource reference",
                };
                ui.heading(title);
                ui.add_space(6.);
                let queued = matches!(
                    dialog,
                    CanvasDialog::Image { .. } | CanvasDialog::Icons { .. }
                );
                let can_submit = self.conflict.is_none() && (!self.busy || queued);
                if !can_submit && !shortcuts {
                    ui.weak("Finish the pending operation before applying this change.");
                }
                // A single-line TextEdit surrenders focus on Enter. Read the
                // key before the widget and retain focus on an invalid draft.
                // Use the modifiers at the key press. Shift may have
                // been released by the end of the frame.
                let enter = ui.input(|i| i.events.iter().any(|event| matches!(event,
                    Event::Key { key: Key::Enter, pressed: true, repeat: false, modifiers, .. }
                        if !modifiers.shift)));
                let focused = ui.memory(|m| m.focused());
                let ready;
                let field = match &mut dialog {
                    CanvasDialog::Shortcuts { query, items } => {
                        ready = false;
                        CanvasShortcut::show(ui, query, items)
                    }
                    CanvasDialog::Rename { value } => {
                        let mut output = TextEdit::singleline(value)
                            .desired_width(f32::INFINITY)
                            .hint_text("Drawing name")
                            .show(ui);
                        if self.focus {
                            output.state.cursor.set_char_range(Some(CCursorRange::two(
                                CCursor::new(0),
                                CCursor::new(value.chars().count()),
                            )));
                            output.state.store(ui.ctx(), output.response.id);
                        }
                        match value.parse::<CanvasTitle>() {
                            Ok(title) => {
                                ui.weak("Your view and history stay the same.");
                                if title != self.summary.title {
                                    rename = Some(title);
                                }
                            }
                            Err(error) => {
                                ui.colored_label(ui.visuals().error_fg_color, error.to_string());
                            }
                        }
                        ready = rename.is_some();
                        output.response.response
                    }
                    CanvasDialog::Text { value, .. } | CanvasDialog::Label { value, .. } => {
                        ui.weak(if existing_label || caption {
                            "Enter saves · Clear to remove · Shift+Enter adds a line"
                        } else {
                            "Enter to save · Shift+Enter for a new line"
                        });
                        let font = CanvasPainter::editing_font(ui, value);
                        let r = ui.add(
                            TextEdit::multiline(value)
                                .font(font)
                                .desired_width(f32::INFINITY)
                                .desired_rows(3)
                                .return_key(KeyboardShortcut::new(Modifiers::SHIFT, Key::Enter)),
                        );
                        ready = !value.trim().is_empty() || text_card || ((existing_label || caption) && value.is_empty());
                        r
                    }
                    CanvasDialog::Reference { address, original, .. } => {
                        ui.weak("Paste a CT address. The reference is never executed.");
                        // TextEdit::singleline silently replaces pasted line endings
                        // with spaces. Keep the source intact for validation.
                        let font = CanvasPainter::editing_font(ui, address);
                        let r = ScrollArea::vertical()
                            .max_height(ui.ctx().content_rect().height() * 0.3)
                            .show(ui, |ui| ui.add(
                                TextEdit::multiline(address)
                                    .font(font)
                                    .desired_rows(1)
                                    .return_key(None)
                                    .desired_width(f32::INFINITY)
                                    .hint_text("ct excalidraw list"),
                            )).inner;
                        let value = CanvasResourceAddress::input(address);
                        let valid = CanvasResourceAddress::valid(value);
                        if !valid && !value.is_empty() {
                            ui.colored_label(ui.visuals().error_fg_color, CanvasResourceAddress::REQUIREMENTS);
                        }
                        ready = valid && original.as_deref() != Some(value);
                        r
                    }
                    CanvasDialog::Image { path, .. } => {
                        ui.weak(format!("Drop {} files, or paste a screenshot with Ctrl+V. Animations show a still frame.", CanvasImageMime::RASTERS));
                        let r = ui.add(
                            TextEdit::singleline(path)
                                .desired_width(f32::INFINITY)
                                .hint_text("Image path"),
                        );
                        ready = !image_path(path).is_empty();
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
                                .hint_text("Search by name or area"),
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
                        let columns = [
                            ReflectedTableColumn::<()>::new("Icon", "key")
                                .with_width(96.)
                                .with_cell_renderer(icon_preview),
                            ReflectedTableColumn::new("Name", "name").with_width(248.),
                            ReflectedTableColumn::new("Area", "category").with_width(128.),
                        ];
                        let height = (ui.ctx().content_rect().height() * 0.46).clamp(60., 330.);
                        let (choice, clicked) = ReflectedTable::new("canvas-icons", &columns)
                            .initially_unsorted()
                            .with_row_height(28.)
                            .show_picker(ui, height, items, *selected, self.focus || r.changed() || up || down);
                        chosen_icon = choice.map(|icon| icon.key);
                        apply |= clicked;
                        if r.lost_focus() && !enter && !clicked {
                            r.request_focus();
                        }
                        r
                    }
                };
                let submitted = enter && focused == Some(field.id);
                if self.focus || (submitted && !(ready && can_submit)) {
                    field.request_focus();
                    self.focus = false;
                } else if submitted {
                    apply = true;
                }
                ui.add_space(10.);
                if shortcuts {
                    cancel = ui.button("Close").clicked();
                    return;
                }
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
            CanvasDialog::Shortcuts { .. } => return,
            CanvasDialog::Rename { .. } => {
                if let Some(title) = rename {
                    self.special(CanvasChange::Rename(title));
                } else {
                    self.dialog = Some(dialog);
                }
                self.focus = true;
                return;
            }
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
                vec![PathBuf::from(image_path(&path))],
            ),
            CanvasDialog::Reference {
                at,
                address,
                original,
            } => match CanvasResourceAddress::input(&address).parse() {
                Ok(address) if original.is_some() => {
                    self.act(CanvasAction::SetReference { address })
                }
                Ok(address) => self.act(CanvasAction::Reference { at, address }),
                Err(error) => self.error = Some(format!("{error:#}")),
            },
            CanvasDialog::Icons { at, .. } => {
                if let Some(key) = chosen_icon {
                    self.special(CanvasChange::Icon(key, at));
                }
            }
        }
        if !self.locked {
            self.tool = CanvasTool::Select;
        }
        self.focus = true;
    }
}
