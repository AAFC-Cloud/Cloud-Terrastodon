use super::canvas_crop_mode::CanvasCropMode;
use super::canvas_dialog::CanvasDialog;
use super::canvas_editor::CanvasEditor;
use super::canvas_file_command::CanvasFileCommand;
use super::canvas_gesture::CanvasGesture;
use super::canvas_image_issue::CanvasImageIssue;
use super::canvas_keyboard::COPY_IMAGE_KEY;
use super::canvas_keyboard::ICON_KEY;
use super::canvas_keyboard::ZEN_KEY;
use super::canvas_keyboard::align_shortcuts;
use super::canvas_keyboard::branch_shortcuts;
use super::canvas_keyboard::distribution_shortcuts;
use super::canvas_keyboard::flip_shortcuts;
use super::canvas_keyboard::group_shortcuts;
use super::canvas_keyboard::layer_shortcuts;
use super::canvas_painter::ACCENT;
use super::canvas_painter::ink;
use super::canvas_painter::paint_arrowhead;
use super::canvas_painter::zoom_label;
use super::canvas_shortcut::CanvasShortcut;
use super::canvas_style_command::CanvasStyleCommand;
use super::canvas_textures::CanvasTextures;
use super::canvas_tool::CanvasTool;
use super::canvas_visible_images::CanvasVisibleImages;
use super::canvas_worker::CanvasWorker;
use crate::portal_tab_open::PortalTabOpen;
use cloud_terrastodon_excalidraw::CanvasAction;
use cloud_terrastodon_excalidraw::CanvasArrowheadSelection;
use cloud_terrastodon_excalidraw::CanvasArrowheadShape;
use cloud_terrastodon_excalidraw::CanvasBranchCount;
use cloud_terrastodon_excalidraw::CanvasCard;
use cloud_terrastodon_excalidraw::CanvasElementKind;
use cloud_terrastodon_excalidraw::CanvasFormat;
use cloud_terrastodon_excalidraw::CanvasHistoryAction;
use cloud_terrastodon_excalidraw::CanvasOpacity;
use cloud_terrastodon_excalidraw::CanvasPathEnd;
use cloud_terrastodon_excalidraw::CanvasTypeface;
use cloud_terrastodon_excalidraw::ExcalidrawArrowhead;
use cloud_terrastodon_excalidraw::ExcalidrawStrokeStyle;
use eframe::egui::Align2;
use eframe::egui::Button;
use eframe::egui::Color32;
use eframe::egui::CursorIcon;
use eframe::egui::FontId;
use eframe::egui::Frame;
use eframe::egui::Key;
use eframe::egui::Label;
use eframe::egui::Margin;
use eframe::egui::Rect;
use eframe::egui::RichText;
use eframe::egui::Sense;
use eframe::egui::Shape;
use eframe::egui::Slider;
use eframe::egui::Stroke;
use eframe::egui::StrokeKind;
use eframe::egui::Ui;
use eframe::egui::Vec2;
use eframe::egui::WidgetInfo;
use eframe::egui::WidgetType;
use eframe::egui::vec2;
use std::collections::HashSet;
use std::time::Instant;

impl CanvasEditor {
    pub fn toolbar(&mut self, ui: &mut Ui, worker: &CanvasWorker) {
        let available = ui.available_width();
        let width = if available > 765. {
            36.
        } else if available > 570. {
            31.
        } else {
            27.
        };
        Frame::NONE
            .inner_margin(Margin::symmetric(6, 4))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(2., 3.);
                    if self.crop.is_some() {
                        self.crop_toolbar(ui);
                        return;
                    }
                    for (tool, key) in CanvasTool::ITEMS {
                        if tool_button(ui, tool, self.tool == tool, key, width) {
                            self.choose(tool);
                        }
                    }
                    ui.add_space(4.);
                    if ui
                        .button("Icons")
                        .on_hover_ui(|ui| {
                            ui.label(format!(
                                "Search CT icons  ·  {}",
                                CanvasShortcut::binding(ICON_KEY)
                            ));
                        })
                        .clicked()
                    {
                        self.icons(self.doc.viewport.center);
                    }
                    if ui
                        .add_enabled(
                            !self.busy && self.conflict.is_none() && self.path.is_empty(),
                            Button::new("Link"),
                        )
                        .on_hover_text("Insert a CT address or drop a resource tab here")
                        .clicked()
                    {
                        let [x, y] = self.doc.viewport.center;
                        let [width, height] = CanvasCard::RESOURCE_SIZE;
                        self.dialog = Some(CanvasDialog::Reference {
                            at: [x - width * 0.5, y - height * 0.5],
                            address: String::new(),
                            original: None,
                            presentation: Default::default(),
                        });
                        self.focus = true;
                    }
                    if ui
                        .selectable_label(self.locked, "Lock")
                        .on_hover_text("Keep drawing with this tool  ·  Q")
                        .clicked()
                    {
                        self.locked = !self.locked;
                        self.focus = true;
                    }
                    let line = matches!(
                        self.tool,
                        CanvasTool::Draw(CanvasElementKind::Arrow | CanvasElementKind::Line)
                    );
                    if line
                        && ui
                            .selectable_label(self.curved, "Curve")
                            .on_hover_text("Smooth through corners  ·  A again with Arrow active")
                            .clicked()
                    {
                        self.curved = !self.curved;
                        self.focus = true;
                    }
                    if !self.path.is_empty() && ui.button("Finish").clicked() {
                        self.end_path(ui.input(|i| !i.modifiers.command && !i.modifiers.ctrl));
                    }
                    if self.tool == CanvasTool::Select
                        && !self.busy
                        && CanvasCropMode::target(&self.doc).is_some()
                        && ui
                            .button("Crop")
                            .on_hover_text("Crop this image  ·  Enter or double-click")
                            .clicked()
                    {
                        self.start_crop();
                    }
                    ui.menu_button("More", |ui| {
                        if ui
                            .add_enabled(
                                self.can_start_input(),
                                Button::new("Find in drawing")
                                    .shortcut_text(CanvasShortcut::command_key(Key::F)),
                            )
                            .clicked()
                        {
                            self.find.activate();
                            ui.close();
                        }
                        if ui
                            .add_enabled(self.can_start_input(), CanvasFileCommand::Open.button())
                            .clicked()
                        {
                            self.file_request = Some(CanvasFileCommand::Open);
                            ui.close();
                        }
                        if ui
                            .add_enabled(
                                self.can_start_input()
                                    && !self.busy
                                    && !self.doc.drawing().elements.is_empty(),
                                Button::new("Copy as PNG")
                                    .shortcut_text(CanvasShortcut::binding(COPY_IMAGE_KEY)),
                            )
                            .on_hover_text(if self.doc.selection.is_empty() {
                                "Copy the entire drawing as an image."
                            } else {
                                "Copy only selected elements and attached labels."
                            })
                            .clicked()
                        {
                            self.copy_image();
                            ui.close();
                        }
                        ui.menu_button("Export", |ui| {
                            for format in CanvasFormat::ALL {
                                let command = CanvasFileCommand::Export(format);
                                if ui
                                    .add_enabled(self.can_start_input(), command.button())
                                    .clicked()
                                {
                                    self.file_request = Some(command);
                                    ui.close();
                                }
                            }
                        });
                        if ui
                            .add_enabled(
                                self.can_change_layout(),
                                Button::new("Zen mode")
                                    .shortcut_text(CanvasShortcut::binding(ZEN_KEY)),
                            )
                            .on_hover_text("Hide drawing tools and resource navigation")
                            .clicked()
                        {
                            self.set_zen(true);
                            ui.ctx().request_repaint();
                            ui.close();
                        }
                        if ui
                            .add(Button::new("Keyboard shortcuts").shortcut_text("?"))
                            .clicked()
                        {
                            self.shortcuts();
                            ui.close();
                        }
                        if ui
                            .add_enabled(
                                !self.busy && self.drop_blocker().is_none(),
                                Button::new("Rename drawing…"),
                            )
                            .on_hover_text("Change the drawing name in your library")
                            .clicked()
                        {
                            self.dialog = Some(CanvasDialog::Rename {
                                value: self.summary.title.to_string(),
                            });
                            self.focus = true;
                            ui.close();
                        }
                        if ui
                            .add(
                                Button::new("Paste image")
                                    .shortcut_text(CanvasShortcut::command_key(Key::V)),
                            )
                            .clicked()
                        {
                            self.paste(worker, self.doc.viewport.center);
                            ui.close();
                        }
                        if ui.button("Insert image file    9").clicked() {
                            self.choose(CanvasTool::Draw(CanvasElementKind::Image));
                            ui.close();
                        }
                        if ui.button("Fit drawing    Shift+1").clicked() {
                            self.act(CanvasAction::Fit {
                                selection: false,
                                zoom_in: false,
                            });
                            ui.close();
                        }
                        if ui
                            .add(
                                Button::new("Select all")
                                    .shortcut_text(CanvasShortcut::command_key(Key::A)),
                            )
                            .clicked()
                        {
                            self.act(CanvasAction::SelectAll);
                            ui.close();
                        }
                        if !self.doc.selection.is_empty() {
                            if !self.busy {
                                if ui.selectable_label(!self.style_hidden, "Style").clicked() {
                                    self.style_hidden = !self.style_hidden;
                                }
                                if self.path.is_empty() && !self.editing_gesture() {
                                    if self.doc.selected_image().is_some() {
                                        self.flip_buttons(ui, true);
                                    }
                                    if self.doc.branch_source().is_some() {
                                        ui.menu_button("Add branch", |ui| {
                                            for (direction, name, shortcut) in branch_shortcuts() {
                                                let hint = CanvasShortcut::binding(shortcut);
                                                if ui
                                                    .add(Button::new(name).shortcut_text(hint))
                                                    .clicked()
                                                {
                                                    self.act(CanvasAction::Branch {
                                                        direction,
                                                        count: CanvasBranchCount::default(),
                                                    });
                                                    self.focus = true;
                                                    ui.close();
                                                }
                                            }
                                        });
                                    }
                                    for (action, shortcut, enabled) in group_shortcuts(&self.doc) {
                                        if !enabled {
                                            continue;
                                        }
                                        let name =
                                            CanvasAction::label(std::slice::from_ref(&action));
                                        let hint = CanvasShortcut::binding(shortcut);
                                        if ui.add(Button::new(name).shortcut_text(hint)).clicked() {
                                            self.act(action);
                                            self.focus = true;
                                            ui.close();
                                        }
                                    }
                                    if self.doc.can_align() {
                                        let distribute = self.doc.can_distribute();
                                        let title = if distribute {
                                            "Align & distribute"
                                        } else {
                                            "Align"
                                        };
                                        ui.menu_button(title, |ui| {
                                            for (direction, name, shortcut) in align_shortcuts() {
                                                let mut button = Button::new(name);
                                                if let Some(key) = shortcut {
                                                    button = button.shortcut_text(
                                                        CanvasShortcut::binding(key),
                                                    );
                                                }
                                                if ui.add(button).clicked() {
                                                    self.act(CanvasAction::Align { direction });
                                                    self.focus = true;
                                                    ui.close();
                                                }
                                            }
                                            if distribute {
                                                ui.separator();
                                                for (direction, name, key) in
                                                    distribution_shortcuts()
                                                {
                                                    let hint = CanvasShortcut::binding(key);
                                                    if ui
                                                        .add(Button::new(name).shortcut_text(hint))
                                                        .clicked()
                                                    {
                                                        self.act(CanvasAction::Distribute {
                                                            direction,
                                                        });
                                                        self.focus = true;
                                                        ui.close();
                                                    }
                                                }
                                            }
                                        });
                                    }
                                    ui.menu_button("Layer", |ui| {
                                        for (direction, name, shortcut) in layer_shortcuts() {
                                            let hint = CanvasShortcut::binding(shortcut);
                                            if ui
                                                .add(Button::new(name).shortcut_text(hint))
                                                .clicked()
                                            {
                                                self.act(CanvasAction::Layer { direction });
                                                self.focus = true;
                                                ui.close();
                                            }
                                        }
                                    });
                                }
                            }
                            for (label, zoom_in) in [
                                ("Fit selection    Shift+2", false),
                                ("Zoom to selection    Shift+3", true),
                            ] {
                                if ui.button(label).clicked() {
                                    self.act(CanvasAction::Fit {
                                        selection: true,
                                        zoom_in,
                                    });
                                    ui.close();
                                }
                            }
                            if let Some(owner) = self.doc.selected().filter(|e| e.can_label()) {
                                let existing = self.doc.drawing().label_for(&owner.id).is_some();
                                ui.separator();
                                let title = if existing {
                                    "Edit label    Enter"
                                } else {
                                    "Add label    Enter"
                                };
                                if ui.button(title).clicked() {
                                    self.edit_text(self.doc.viewport.center);
                                    ui.close();
                                }
                                if existing
                                    && ui
                                        .button("Unbind label")
                                        .on_hover_text("Keep the words as a separate text element")
                                        .clicked()
                                {
                                    self.act(CanvasAction::UnbindLabel);
                                    ui.close();
                                }
                                if existing && ui.button("Remove label").clicked() {
                                    self.act(CanvasAction::Label {
                                        text: String::new(),
                                    });
                                    ui.close();
                                }
                                ui.separator();
                            }
                            if ui
                                .add(
                                    Button::new("Copy")
                                        .shortcut_text(CanvasShortcut::command_key(Key::C)),
                                )
                                .clicked()
                            {
                                self.copy_selection(false);
                                ui.close();
                            }
                            if ui
                                .add(
                                    Button::new("Cut")
                                        .shortcut_text(CanvasShortcut::command_key(Key::X)),
                                )
                                .clicked()
                            {
                                self.copy_selection(true);
                                ui.close();
                            }
                            if ui
                                .add(
                                    Button::new("Duplicate")
                                        .shortcut_text(CanvasShortcut::command_key(Key::D)),
                                )
                                .clicked()
                            {
                                self.act(CanvasAction::Duplicate { delta: [16., 16.] });
                                ui.close();
                            }
                            let delete = if self.active_bend().is_some() {
                                "Remove bend    Del"
                            } else {
                                "Delete    Del"
                            };
                            if ui.button(delete).clicked() {
                                self.delete_selection();
                                ui.close();
                            }
                        }
                    });
                });
            });
    }

    pub fn footer(
        &mut self,
        ui: &mut Ui,
        images: &CanvasVisibleImages,
        textures: &mut CanvasTextures,
    ) {
        if let Some(until) = self.copied_style_until {
            let remaining = until.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                self.copied_style_until = None;
            } else {
                // egui can wake slightly before a scheduled deadline.
                ui.ctx().request_repaint_after(remaining);
            }
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.;
            // Reading a diagnostic or retrying a texture never edits the scene.
            if self.conflict.is_some() {
                CanvasImageIssue::menu(ui, &images.issues, textures);
                ui.weak("Resolve the save conflict above.");
                return;
            }
            let command = CanvasShortcut::command_name();
            if let Some(CanvasGesture::Branch { count, .. }) = &self.gesture {
                let noun = if count.get() == 1 {
                    "child"
                } else {
                    "children"
                };
                ui.strong(format!("{} {noun}", count.get()));
                let hint =
                    format!("Release {command} to add · Esc to cancel · Repeat arrow for more");
                ui.add(Label::new(hint).truncate());
                return;
            }
            if self.zen {
                if ui
                    .add_enabled(self.can_change_layout(), Button::new("Exit Zen"))
                    .on_hover_text(format!(
                        "Show drawing tools  ·  {}",
                        CanvasShortcut::binding(ZEN_KEY)
                    ))
                    .clicked()
                {
                    self.set_zen(false);
                    ui.ctx().request_repaint();
                }
                if CanvasImageIssue::menu(ui, &images.issues, textures) {
                    self.focus = true;
                }
                ui.add_space(4.);
                ui.weak(zoom_label(self.doc.viewport.zoom));
                ui.add_space(4.);
                let tool = if self.crop.is_some() {
                    "Crop"
                } else {
                    self.tool.label()
                };
                ui.strong(tool);
            } else {
                self.footer_controls(ui, images, textures);
            }
            if let Some(target) = self
                .doc
                .selected()
                .and_then(|e| e.resource_address())
                .and_then(super::canvas_resource_link::target)
            {
                let response = ui.link("Open resource").on_hover_text(format!(
                    "Open {} · Double-click the card to open · Enter to edit",
                    target.title()
                ));
                if let Some(open) = PortalTabOpen::from_navigation_response(&response, || target) {
                    self.link_request = Some(open);
                }
            }
            if ui.available_width() > 135. {
                ui.add_space(6.);
                let hint = if !self.pastes.is_empty() {
                    format!("Adding {} · pan, zoom or paste", self.pastes.len())
                } else if self.busy {
                    "Processing · pan or zoom".to_owned()
                } else if !self.path.is_empty() {
                    "Click to bend · Enter to finish".to_owned()
                } else if let Some(mode) = &self.crop {
                    if mode.source.is_none() {
                        "Waiting for image dimensions…".to_owned()
                    } else if ui.available_width() > 395. {
                        format!(
                            "Drag edges to crop · Shift keeps proportions · {} keeps center",
                            CanvasShortcut::alt_name()
                        )
                    } else {
                        "Drag an edge · Enter to finish".to_owned()
                    }
                } else if self.copied_style_until.is_some() {
                    let paste = CanvasShortcut::binding(CanvasStyleCommand::Paste.shortcut());
                    format!("Style copied  ·  {paste} to paste")
                } else if self.tool == CanvasTool::Draw(CanvasElementKind::Arrow) {
                    format!("Drag to connect · {command} for a free arrow")
                } else if self.saving {
                    "Saving…".to_owned()
                } else if let Some(progress) = images.progress() {
                    progress
                } else if self.active_bend().is_some() {
                    "Bend · Arrows to move · Del to remove · Esc to leave".to_owned()
                } else if self.tool == CanvasTool::Select
                    && let Some(path) = self.doc.selected().filter(|e| e.can_edit_bends())
                {
                    if path.points.len() == 2 {
                        "Drag a midpoint to bend".to_owned()
                    } else {
                        "Drag a midpoint to bend · Click a bend to edit".to_owned()
                    }
                } else if self.doc.selected().is_some_and(|e| e.can_edit_reference()) {
                    "Enter to edit reference".to_owned()
                } else if self.doc.selected().is_some_and(|e| e.has_json_caption()) {
                    format!(
                        "Enter to edit caption  ·  r{}",
                        self.summary.revision.number
                    )
                } else if self.doc.selected().is_some_and(|e| {
                    e.card.as_ref().is_some_and(|card| card.abbreviated) && e.can_edit_text()
                }) {
                    "Enter to see the original text".to_owned()
                } else if CanvasCropMode::target(&self.doc).is_some() {
                    "Enter to crop  ·  Shift+H or Shift+V to flip".to_owned()
                } else if self.doc.branch_source().is_some() {
                    format!("Enter to label  ·  {command}+Arrow to branch")
                } else if self.doc.selected().is_some_and(|e| e.can_label()) {
                    format!("Enter to label  ·  r{}", self.summary.revision.number)
                } else if self.doc.selection.is_empty() {
                    let count = self.doc.drawing().elements.len();
                    let unit = if count == 1 { "element" } else { "elements" };
                    format!("{count} {unit}  ·  r{}", self.summary.revision.number)
                } else if self.doc.selection.len() > 1 {
                    format!(
                        "{} selected  ·  {command}+click for one",
                        self.doc.selection.len()
                    )
                } else {
                    format!(
                        "{} selected  ·  r{}",
                        self.doc.selection.len(),
                        self.summary.revision.number
                    )
                };
                ui.add(Label::new(RichText::new(hint).weak().small()).truncate());
            }
        });
    }

    fn footer_controls(
        &mut self,
        ui: &mut Ui,
        images: &CanvasVisibleImages,
        textures: &mut CanvasTextures,
    ) {
        let issues_first = ui.available_width() < 420.;
        if issues_first && CanvasImageIssue::menu(ui, &images.issues, textures) {
            self.focus = true;
        }
        if ui
            .button("−")
            .on_hover_text(format!(
                "Zoom out  ·  {}",
                CanvasShortcut::command_key(Key::Minus)
            ))
            .clicked()
        {
            self.zoom(1. / 1.2, None);
            self.focus = true;
        }
        if ui
            .button(zoom_label(self.doc.viewport.zoom))
            .on_hover_text(format!(
                "Reset zoom  ·  {}",
                CanvasShortcut::command_key(Key::Num0)
            ))
            .clicked()
        {
            self.zoom(1. / self.doc.viewport.zoom, None);
            self.focus = true;
        }
        if ui
            .button("+")
            .on_hover_text(format!(
                "Zoom in  ·  {}",
                CanvasShortcut::command_key(Key::Plus)
            ))
            .clicked()
        {
            self.zoom(1.2, None);
            self.focus = true;
        }
        if ui
            .button("Fit")
            .on_hover_text("Fit all  ·  Shift+1")
            .clicked()
        {
            self.act(CanvasAction::Fit {
                selection: false,
                zoom_in: false,
            });
            self.focus = true;
        }
        ui.add_space(4.);
        if ui
            .add_enabled(
                self.can_history(CanvasHistoryAction::Undo),
                Button::new("Undo"),
            )
            .on_hover_text(CanvasShortcut::command_key(Key::Z))
            .clicked()
        {
            self.history_action(CanvasHistoryAction::Undo);
        }
        if ui
            .add_enabled(
                self.can_history(CanvasHistoryAction::Redo),
                Button::new("Redo"),
            )
            .on_hover_text(CanvasShortcut::redo_keys())
            .clicked()
        {
            self.history_action(CanvasHistoryAction::Redo);
        }
        if !issues_first && CanvasImageIssue::menu(ui, &images.issues, textures) {
            self.focus = true;
        }
        if !self.busy
            && !self.doc.selection.is_empty()
            && ui.available_width() > 70.
            && ui.selectable_label(!self.style_hidden, "Style").clicked()
        {
            self.style_hidden = !self.style_hidden;
        }
    }

    fn crop_toolbar(&mut self, ui: &mut Ui) {
        let idle = self.gesture.is_none();
        if ui
            .add_enabled(idle, Button::new("Done").selected(true))
            .on_hover_text("Leave crop mode  ·  Enter or Esc")
            .clicked()
        {
            self.crop = None;
            self.focus = true;
            return;
        }
        ui.add_space(6.);
        let clipped = self
            .doc
            .selected()
            .is_some_and(|item| (0..2).any(|i| (item.uv[1][i] - item.uv[0][i]).abs() < 1.));
        if ui
            .add_enabled(
                idle && clipped && self.crop.as_ref().is_some_and(|mode| mode.source.is_some()),
                Button::new("Reset crop"),
            )
            .on_hover_text("Restore the entire image at its current scale")
            .clicked()
        {
            self.act(CanvasAction::ResetCrop);
            self.focus = true;
        }
        // Controls stay put when the live pixel count gains or loses a digit.
        let compact = ui.available_size_before_wrap().x < 334.;
        if compact {
            ui.menu_button("Flip", |ui| self.flip_buttons(ui, true));
        } else {
            self.flip_buttons(ui, false);
        }
        // Reserve the same readout width throughout the gesture so the
        // hint cannot move or disappear as dimensions change.
        let remaining = ui.available_size_before_wrap().x;
        let readout = 128.;
        if remaining > 82. {
            ui.separator();
            let info = self
                .crop_dimensions()
                .unwrap_or_else(|| "Loading image…".to_owned());
            let width = ui.available_size_before_wrap().x.min(readout);
            ui.add_sized(
                vec2(width, ui.spacing().interact_size.y),
                Label::new(RichText::new(&info).strong()).truncate(),
            )
            .on_hover_text(info);
        }
        if !compact && remaining > readout + 148. {
            ui.separator();
            ui.add(Label::new(RichText::new("Drag to reposition").weak()).truncate())
                .on_hover_text("Drag inside the crop to reposition the original image");
        }
    }

    fn flip_buttons(&mut self, ui: &mut Ui, menu: bool) {
        for (axis, label, shortcut) in flip_shortcuts() {
            let hint = CanvasShortcut::binding(shortcut);
            let button = if menu {
                Button::new(label).shortcut_text(&hint)
            } else {
                Button::new(label)
            };
            if ui
                .add_enabled(self.gesture.is_none(), button)
                .on_hover_text(hint)
                .clicked()
            {
                self.act(CanvasAction::FlipImage { axis });
                self.focus = true;
                if menu {
                    ui.close();
                }
            }
        }
    }

    pub(super) fn style_window(&mut self, ui: &mut Ui, area: eframe::egui::Rect) {
        if self.zen
            || self.style_hidden
            || self.dialog.is_some()
            || self.crop.is_some()
            || self.doc.selection.is_empty()
        {
            return;
        }
        let mut visible = true;
        eframe::egui::Window::new("Style")
            .id(ui.id().with(("style", self.summary.id)))
            .open(&mut visible)
            .constrain_to(area)
            .default_pos(area.right_top() + Vec2::new(-238., 10.))
            .default_width(212.)
            .resizable(false)
            .vscroll(true)
            .max_height((area.height() - 45.).max(60.))
            .show(ui.ctx(), |ui| self.style_menu(ui));
        self.style_hidden = !visible;
    }

    fn style_menu(&mut self, ui: &mut Ui) {
        for command in CanvasStyleCommand::ALL {
            let hint = CanvasShortcut::binding(command.shortcut());
            if ui
                .add_enabled(
                    self.can_start_input() && command.available(ui),
                    Button::new(command.name()).shortcut_text(hint),
                )
                .clicked()
            {
                command.perform(self, ui);
                self.focus = true;
                return;
            }
        }
        ui.separator();
        let mut edit = None;
        let selected_fonts = {
            let mut fonts = self.doc.selected_text().map(|(_, text)| text.typeface);
            fonts
                .next()
                .map(|first| fonts.all(|font| font == first).then_some(first))
        };
        if let Some(current) = selected_fonts {
            ui.strong("Font");
            ui.horizontal_wrapped(|ui| {
                for (family, label) in [
                    (CanvasTypeface::Excalifont, "Excalifont"),
                    (CanvasTypeface::Sans, "Sans"),
                    (CanvasTypeface::Sketch, "Sketch"),
                    (CanvasTypeface::Mono, "Mono"),
                ] {
                    if ui
                        .selectable_label(current == Some(family), label)
                        .clicked()
                        && current != Some(family)
                    {
                        edit = Some(CanvasAction::SetFont { family });
                    }
                }
            });
        }
        let arrow = self.doc.selected_arrowheads();
        for (fill, label) in [(false, "Stroke"), (true, "Fill")] {
            if fill && arrow.is_some() {
                continue;
            }
            ui.strong(label);
            ui.horizontal(|ui| {
                let colors = if fill {
                    [
                        "transparent",
                        "#ffe3e3",
                        "#d3f9d8",
                        "#d0ebff",
                        "#fff3bf",
                        "#e5dbff",
                    ]
                } else {
                    [
                        "#1e1e1e", "#e03131", "#2f9e44", "#1971c2", "#f08c00", "#6741d9",
                    ]
                };
                ui.spacing_mut().item_spacing.x = 4.;
                for color in colors {
                    let bg = ink(color, 1., Color32::TRANSPARENT);
                    let label = if color == "transparent" { "∕" } else { "" };
                    if ui
                        .add(
                            Button::new(label)
                                .min_size(Vec2::splat(23.))
                                .fill(bg)
                                .stroke(Stroke::new(1., Color32::from_gray(160))),
                        )
                        .on_hover_text(color)
                        .clicked()
                    {
                        edit = Some(CanvasAction::Style {
                            stroke: (!fill).then(|| color.into()),
                            fill: fill.then(|| color.into()),
                            weight: None,
                            pattern: None,
                            rounded: None,
                            opacity: None,
                        });
                    }
                }
                let source = match &self.style_preview {
                    Some(CanvasAction::Style {
                        stroke,
                        fill: background,
                        ..
                    }) => {
                        if fill {
                            background.as_deref()
                        } else {
                            stroke.as_deref()
                        }
                    }
                    _ => None,
                }
                .or_else(|| {
                    self.doc.selected().map(|item| {
                        if fill {
                            item.fill.as_str()
                        } else {
                            item.stroke.as_str()
                        }
                    })
                });
                let [r, g, b, _] = ink(source.unwrap_or("#ffffff"), 1., Color32::WHITE).to_array();
                let mut rgb = [r, g, b];
                if ui
                    .color_edit_button_srgb(&mut rgb)
                    .on_hover_text(format!("Custom {} color", label.to_lowercase()))
                    .changed()
                {
                    let [r, g, b] = rgb;
                    let color = format!("#{r:02x}{g:02x}{b:02x}");
                    edit = Some(CanvasAction::Style {
                        stroke: (!fill).then(|| color.clone()),
                        fill: fill.then_some(color),
                        weight: None,
                        pattern: None,
                        rounded: None,
                        opacity: None,
                    });
                }
            });
        }
        ui.horizontal(|ui| {
            for width in [1., 2., 4.] {
                if ui.button(format!("{width} px")).clicked() {
                    edit = Some(CanvasAction::Style {
                        weight: Some(width),
                        stroke: None,
                        fill: None,
                        pattern: None,
                        rounded: None,
                        opacity: None,
                    });
                }
            }
        });
        let selected = if let Some(item) = self.doc.selected() {
            vec![item]
        } else {
            let ids = self.doc.selection.iter().collect::<HashSet<_>>();
            self.doc
                .drawing()
                .elements
                .iter()
                .filter(|item| ids.contains(&item.id))
                .collect()
        };
        if !selected.is_empty() && selected.iter().all(|item| item.can_style_stroke()) {
            ui.horizontal(|ui| {
                for (pattern, name) in [
                    (ExcalidrawStrokeStyle::Solid, "Solid"),
                    (ExcalidrawStrokeStyle::Dashed, "Dashed"),
                    (ExcalidrawStrokeStyle::Dotted, "Dotted"),
                ] {
                    let active = selected
                        .iter()
                        .all(|item| item.stroke_style == Some(pattern));
                    if ui.selectable_label(active, name).clicked() && !active {
                        edit = Some(CanvasAction::Style {
                            pattern: Some(pattern),
                            stroke: None,
                            fill: None,
                            weight: None,
                            rounded: None,
                            opacity: None,
                        });
                    }
                }
            });
        }
        let current = self.doc.selected_opacity();
        let mut percent = match self.style_preview.as_ref() {
            Some(CanvasAction::Style {
                opacity: Some(opacity),
                ..
            }) => opacity.percent(),
            _ => (current.unwrap_or(1.) * 100.).round() as u8,
        };
        let mixed =
            current.is_none() && self.doc.selection.len() > 1 && self.style_preview.is_none();
        ui.label(if mixed {
            "Opacity  ·  Mixed".to_owned()
        } else {
            format!("Opacity  ·  {percent}%")
        });
        let response = ui
            .scope(|ui| {
                let rail = ui.visuals().text_color().linear_multiply(0.42);
                ui.visuals_mut().widgets.inactive.bg_fill = rail;
                ui.visuals_mut().selection.bg_fill = ACCENT;
                ui.add(
                    Slider::new(&mut percent, 0..=100)
                        .show_value(false)
                        .trailing_fill(true),
                )
            })
            .inner;
        #[cfg(test)]
        ui.data_mut(|d| d.insert_temp(eframe::egui::Id::new("test-opacity"), response.rect));
        if response.changed() || mixed && response.clicked() {
            edit = Some(CanvasAction::Style {
                stroke: None,
                fill: None,
                weight: None,
                pattern: None,
                rounded: None,
                opacity: CanvasOpacity::try_from(percent).ok(),
            });
        }
        if let Some([start, end]) = arrow {
            ui.separator();
            ui.strong("Arrowheads");
            for (at, current) in [(CanvasPathEnd::Start, start), (CanvasPathEnd::End, end)] {
                if let Some(action) = arrowhead_picker(ui, at, current) {
                    edit = Some(action);
                }
            }
            ui.separator();
        }
        if !selected.is_empty() && selected.iter().all(|item| item.can_round()) {
            ui.horizontal(|ui| {
                for (label, rounded) in [("Sharp", false), ("Round", true)] {
                    let active = selected.iter().all(|item| item.rounded == rounded);
                    if ui.selectable_label(active, label).clicked() && !active {
                        edit = Some(CanvasAction::Style {
                            weight: None,
                            stroke: None,
                            fill: None,
                            pattern: None,
                            rounded: Some(rounded),
                            opacity: None,
                        });
                    }
                }
            });
        }
        // Keep a drag transient until release. Each adjustment creates one undo step.
        if let Some(action) = edit {
            self.style_preview = Some(action);
            ui.ctx().request_repaint();
        }
        if !ui.input(|input| input.pointer.primary_down())
            && let Some(action) = self.style_preview.take()
        {
            self.act(action);
            self.focus = true;
        }
    }
}

fn arrowhead_picker(
    ui: &mut Ui,
    at: CanvasPathEnd,
    current: CanvasArrowheadSelection,
) -> Option<CanvasAction> {
    let label =
        |shape: Option<ExcalidrawArrowhead>| shape.map_or("None", ExcalidrawArrowhead::label);
    let side = if at == CanvasPathEnd::Start {
        "Start"
    } else {
        "End"
    };
    let name = match current {
        CanvasArrowheadSelection::Uniform(shape) => label(shape),
        CanvasArrowheadSelection::Other => "Other",
        CanvasArrowheadSelection::Mixed => "Mixed",
    };
    let mut edit = None;
    ui.menu_button(format!("{side}  ·  {name}"), |ui| {
        ui.spacing_mut().item_spacing = vec2(4., 3.);
        let mut hovered = None;
        let mut focused = None;
        for row in ExcalidrawArrowhead::CHOICES.chunks(3) {
            ui.horizontal(|ui| {
                for &shape in row {
                    let selected = current == CanvasArrowheadSelection::Uniform(shape);
                    let label = label(shape);
                    let (rect, response) = ui.allocate_exact_size(vec2(56., 30.), Sense::click());
                    response.widget_info(|| {
                        WidgetInfo::selected(
                            WidgetType::Button,
                            response.enabled(),
                            selected,
                            format!("{side} · {label}"),
                        )
                    });
                    let visuals = ui.style().interact_selectable(&response, selected);
                    let paper = if selected || response.hovered() || response.has_focus() {
                        visuals.bg_fill
                    } else {
                        ui.visuals().extreme_bg_color
                    };
                    let stroke = Stroke::new(1.6, visuals.fg_stroke.color);
                    let painter = ui.painter();
                    painter.rect_filled(rect, 4, paper);
                    let path = [[-27., 0.], [27., 0.]];
                    let pos = |[x, y]: [f64; 2]| rect.center() + vec2(x as f32, y as f32) * 0.72;
                    painter.line_segment(path.map(pos), stroke);
                    let ends = if at == CanvasPathEnd::Start {
                        [shape, None]
                    } else {
                        [None, shape]
                    };
                    for head in CanvasArrowheadShape::along(&path, &path, 2., false, ends) {
                        paint_arrowhead(painter, &head, pos, stroke, paper);
                    }
                    if response.hovered() {
                        hovered = Some(label);
                    }
                    if response.has_focus() {
                        focused = Some(label);
                    }
                    if response.clicked() {
                        edit = Some(CanvasAction::Arrowhead { at, shape });
                        ui.close();
                    }
                }
            });
        }
        ui.weak(hovered.or(focused).unwrap_or(name));
    });
    edit
}

fn tool_button(ui: &mut Ui, tool: CanvasTool, active: bool, keys: &[Key], side: f32) -> bool {
    let (r, response) = ui.allocate_exact_size(Vec2::splat(side), Sense::click());
    let p = ui.painter();
    let dark = ui.visuals().dark_mode;
    let color = if active && !dark {
        ACCENT
    } else {
        ui.visuals().text_color()
    };
    let stroke = Stroke::new(1.65, color);
    if active || response.hovered() {
        p.rect_filled(
            r,
            6,
            if active {
                if dark {
                    Color32::from_rgb(68, 56, 135)
                } else {
                    Color32::from_rgb(230, 225, 255)
                }
            } else {
                ui.visuals().widgets.hovered.weak_bg_fill
            },
        );
    }
    let center = r.center() - Vec2::splat(1.5);
    let at = |x: f32, y: f32| center + vec2(x, y) * (side / 34.);
    let line = |points: &[(f32, f32)]| {
        p.add(Shape::line(
            points.iter().map(|&(x, y)| at(x, y)).collect(),
            stroke,
        ));
    };
    let box_rect = Rect::from_min_max(at(-8., -6.), at(8., 6.));
    match tool {
        CanvasTool::Select => {
            line(&[(-6., -8.), (8., 0.), (1., 1.), (-2., 8.), (-6., -8.)]);
            line(&[(1., 1.), (7., 8.)]);
        }
        CanvasTool::Hand => line(&[
            (-5., 7.),
            (-9., -1.),
            (-8., -3.),
            (-5., 0.),
            (-5., -7.),
            (-3., -8.),
            (-2., -2.),
            (-1., -9.),
            (1., -9.),
            (1., -2.),
            (3., -7.),
            (5., -7.),
            (5., -1.),
            (7., -5.),
            (8., -3.),
            (7., 4.),
            (4., 8.),
            (-5., 7.),
        ]),
        CanvasTool::Erase => line(&[
            (-3., 7.),
            (-8., 2.),
            (2., -8.),
            (9., -1.),
            (1., 7.),
            (-3., 7.),
            (8., 7.),
            (1., 7.),
            (-5., 1.),
        ]),
        CanvasTool::Draw(kind) => match kind {
            CanvasElementKind::Rectangle => {
                p.rect_stroke(box_rect, 2, stroke, StrokeKind::Middle);
            }
            CanvasElementKind::Diamond => {
                line(&[(0., -8.), (8., 0.), (0., 8.), (-8., 0.), (0., -8.)])
            }
            CanvasElementKind::Ellipse => {
                p.circle_stroke(center, side * 0.22, stroke);
            }
            CanvasElementKind::Text => line(&[
                (-7., -4.),
                (-7., -7.),
                (7., -7.),
                (7., -4.),
                (7., -7.),
                (0., -7.),
                (0., 7.),
                (-3., 7.),
                (3., 7.),
            ]),
            CanvasElementKind::Line => line(&[(-8., 6.), (8., -6.)]),
            CanvasElementKind::Arrow => {
                line(&[(-8., 6.), (7., -6.), (6., 1.), (7., -6.), (0., -6.)])
            }
            CanvasElementKind::Freedraw => line(&[
                (-8., 8.),
                (-6., 2.),
                (5., -9.),
                (9., -5.),
                (-2., 6.),
                (-8., 8.),
                (-6., 2.),
                (-2., 6.),
            ]),
            CanvasElementKind::Image => {
                p.rect_stroke(box_rect, 2, stroke, StrokeKind::Middle);
                line(&[(-7., 4.), (-3., 0.), (0., 3.), (3., -1.), (8., 4.)]);
                p.circle_filled(at(-3., -3.), 1.45, color);
            }
            CanvasElementKind::Unknown => {}
        },
    }
    if side >= 31.
        && let Some(last) = keys.last()
    {
        let label = last.name();
        p.text(
            r.right_bottom() - Vec2::splat(2.),
            Align2::RIGHT_BOTTOM,
            label,
            FontId::proportional(8.),
            color.gamma_multiply(0.72),
        );
    }
    response
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_ui(|ui| {
            ui.label(format!(
                "{}  ·  {}",
                tool.label(),
                CanvasTool::key_names(keys)
            ));
        })
        .clicked()
}
