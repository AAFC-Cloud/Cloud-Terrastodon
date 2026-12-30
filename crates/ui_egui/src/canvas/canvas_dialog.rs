use super::canvas_change::CanvasChange;
use super::canvas_editor::CanvasEditor;
use super::canvas_painter::CanvasPainter;
use super::canvas_shortcut::CanvasShortcut;
use super::canvas_tool::CanvasTool;
use super::canvas_worker::CanvasWorker;
use crate::icons::icon_preview;
use cloud_terrastodon_excalidraw::CanvasAction;
use cloud_terrastodon_excalidraw::CanvasCardPresentation;
use cloud_terrastodon_excalidraw::CanvasElementKind;
use cloud_terrastodon_excalidraw::CanvasIcon;
use cloud_terrastodon_excalidraw::CanvasImageMime;
use cloud_terrastodon_excalidraw::CanvasResourceAddress;
use cloud_terrastodon_excalidraw::CanvasTitle;
use cloud_terrastodon_ui_shell::reflected_table::ReflectedTable;
use cloud_terrastodon_ui_shell::reflected_table_column::ReflectedTableColumn;
use eframe::egui::Align;
use eframe::egui::Button;
use eframe::egui::Event;
use eframe::egui::Key;
use eframe::egui::KeyboardShortcut;
use eframe::egui::Modal;
use eframe::egui::Modifiers;
use eframe::egui::Rect;
use eframe::egui::ScrollArea;
use eframe::egui::TextEdit;
use eframe::egui::Ui;
use eframe::egui::UiBuilder;
use eframe::egui::text::CCursor;
use eframe::egui::text::CCursorRange;
use eframe::egui::vec2;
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
        original: Option<(String, CanvasCardPresentation)>,
        presentation: CanvasCardPresentation,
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

fn card_icon_picker(ui: &mut Ui, presentation: &mut CanvasCardPresentation) {
    ui.horizontal(|ui| {
        ui.label("Icon");
        if let Some(key) = presentation.icon
            && let Ok(image) = crate::icons::canvas_icon_image(key)
        {
            ui.add(image.fit_to_exact_size(eframe::egui::Vec2::splat(24.)));
        }
        let label = presentation
            .icon
            .map(|key| key.to_string())
            .unwrap_or_else(|| "Automatic".into());
        ui.menu_button(label, |ui| {
            ui.set_width(300.);
            if ui
                .selectable_label(presentation.icon.is_none(), "Automatic")
                .clicked()
            {
                presentation.icon = None;
                ui.close();
            }
            let id = ui.make_persistent_id("card-icon-search");
            let mut query = ui
                .data_mut(|d| d.remove_temp::<String>(id))
                .unwrap_or_default();
            let changed = ui
                .add(TextEdit::singleline(&mut query).hint_text("Search icons"))
                .changed();
            let items = CanvasIcon::search(&query);
            ui.data_mut(|d| d.insert_temp(id, query));
            let Ok(items) = items else {
                ui.label("Icon registry unavailable");
                return;
            };
            let mut scroll = ScrollArea::vertical().max_height(220.);
            if changed {
                scroll = scroll.vertical_scroll_offset(0.);
            }
            scroll.show_rows(ui, 26., items.len(), |ui, rows| {
                for icon in &items[rows] {
                    let mut button =
                        Button::new(&icon.name).selected(presentation.icon == Some(icon.key));
                    if let Ok(image) = crate::icons::canvas_icon_image(icon.key) {
                        button = Button::image_and_text(
                            image.fit_to_exact_size(eframe::egui::Vec2::splat(22.)),
                            &icon.name,
                        )
                        .selected(presentation.icon == Some(icon.key));
                    }
                    if ui.add(button).clicked() {
                        presentation.icon = Some(icon.key);
                        ui.close();
                    }
                }
            });
        });
    });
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
            let presentation = owner
                .reference
                .card_presentation
                .clone()
                .unwrap_or_default();
            self.dialog = Some(CanvasDialog::Reference {
                at,
                address: address.to_owned(),
                original: Some((address.to_owned(), presentation.clone())),
                presentation,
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

    /// Keep the existing draft and undo boundaries while editing at world coordinates.
    pub(super) fn inline_text(&mut self, ui: &mut Ui, surface: &CanvasPainter) -> bool {
        let selected = self.doc.selected();
        let (value, at, center, allow_empty, item) = match self.dialog.as_mut() {
            Some(CanvasDialog::Text { at, edit, value }) => {
                let item = if *edit { selected } else { None };
                if item.is_some_and(|e| e.json_node.is_some() || e.has_json_caption()) {
                    return false;
                }
                (
                    value,
                    item.map_or(surface.pos(*at), |e| surface.rect(e.bounds).min),
                    false,
                    false,
                    item,
                )
            }
            Some(CanvasDialog::Label { value, original }) => {
                let Some(owner) = selected else { return false };
                let label = self.doc.drawing().label_for(&owner.id);
                (
                    value,
                    surface.rect(label.unwrap_or(owner).bounds).center(),
                    true,
                    !original.is_empty(),
                    label,
                )
            }
            _ => return false,
        };
        let size = (item.map_or(20., |e| e.font_size) * surface.view.zoom).clamp(10., 96.) as f32;
        let font = surface.element_font(
            size,
            value,
            item.map_or(self.creation_style.family, |e| e.typeface),
        );
        let width = if center {
            selected.map_or(200., |e| surface.rect(e.bounds).width() - 10.)
        } else {
            value
                .lines()
                .map(|line| {
                    ui.painter()
                        .layout_no_wrap(line.into(), font.clone(), ui.visuals().text_color())
                        .size()
                        .x
                })
                .fold(128., f32::max)
                + 24.
        }
        .clamp(64., surface.area.width().max(64.));
        let height =
            (size * 1.4 * value.split('\n').count() as f32 + 8.).min(surface.area.height());
        let dim = vec2(width, height);
        let rect = if center {
            Rect::from_center_size(at, dim)
        } else {
            Rect::from_min_size(at, dim)
        };
        let rect = rect.translate((rect.max.min(surface.area.max) - rect.max).min(vec2(0., 0.)));
        let rect = rect.translate((surface.area.min - rect.min).max(vec2(0., 0.)));
        let mut child = ui.new_child(
            UiBuilder::new()
                .id_salt(surface.id.with("inline"))
                .max_rect(rect),
        );
        child.set_clip_rect(surface.area.intersect(ui.clip_rect()));
        let escape = ui.input(|i| i.key_pressed(Key::Escape));
        let enter=ui.input(|i|i.events.iter().any(|event|matches!(event,Event::Key{key:Key::Enter,pressed:true,repeat:false,modifiers,..} if !modifiers.shift)));
        // egui invokes the layouter again after inserting the current frame's
        // text. Free text must not soft-wrap to the previous frame's width.
        let mut layout = |ui: &Ui, buffer: &dyn eframe::egui::TextBuffer, wrap_width: f32| {
            ui.painter().layout(
                buffer.as_str().to_owned(),
                font.clone(),
                ui.visuals().text_color(),
                if center { wrap_width } else { f32::INFINITY },
            )
        };
        let response = child.add(
            TextEdit::multiline(value)
                .layouter(&mut layout)
                .font(font.clone())
                .desired_width(width)
                .desired_rows(1)
                .horizontal_align(if center { Align::Center } else { Align::Min })
                .return_key(KeyboardShortcut::new(Modifiers::SHIFT, Key::Enter)),
        );
        if self.focus {
            response.request_focus();
            self.focus = false;
            return true;
        }
        let outside = response.clicked_elsewhere();
        let valid = !value.trim().is_empty() || (allow_empty && value.is_empty());
        if escape || outside && !valid {
            self.dialog = None;
        } else if (enter || outside) && valid && !self.busy {
            match self.dialog.take() {
                Some(CanvasDialog::Label { value, .. }) => {
                    self.act(CanvasAction::Label { text: value })
                }
                Some(CanvasDialog::Text { at, edit, value }) => self.act(if edit {
                    CanvasAction::SetText { text: value }
                } else {
                    CanvasAction::Text { at, text: value }
                }),
                _ => unreachable!(),
            }
            if !self.locked {
                self.tool = CanvasTool::Select;
            }
        } else {
            response.request_focus();
            return true;
        }
        response.surrender_focus();
        self.focus = true;
        true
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
                    CanvasDialog::Reference { address, original, presentation, .. } => {
                        ui.label("Title");
                        ui.add(TextEdit::singleline(&mut presentation.title).hint_text("Use destination name").desired_width(f32::INFINITY));
                        ui.label("Subtitle");
                        ui.add(TextEdit::singleline(&mut presentation.subtitle).hint_text("Optional").desired_width(f32::INFINITY));
                        card_icon_picker(ui, presentation);
                        ui.label("Location");
                        ui.weak("CT addresses are never executed as commands.");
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
                        ready = valid && original.as_ref().is_none_or(|(old, style)| old != value || style != presentation);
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
                presentation,
            } => match CanvasResourceAddress::input(&address).parse::<CanvasResourceAddress>() {
                Ok(address) => {
                    let mut changes = Vec::new();
                    if let Some((old, _)) = &original {
                        if old != address.as_str() {
                            changes.push(CanvasAction::SetReference { address });
                        }
                    } else {
                        changes.push(CanvasAction::Reference { at, address });
                    }
                    if original.map(|(_, style)| style).unwrap_or_default() != presentation {
                        changes.push(CanvasAction::SetCard { presentation });
                    }
                    self.actions(&changes);
                }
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
