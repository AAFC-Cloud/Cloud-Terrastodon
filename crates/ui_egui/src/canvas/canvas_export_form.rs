use super::canvas_painter::CanvasPainter;
use super::canvas_textures::CanvasTextures;
use cloud_terrastodon_excalidraw::CanvasExportOptions;
use cloud_terrastodon_excalidraw::CanvasExportRegion;
use cloud_terrastodon_excalidraw::CanvasFormat;
use cloud_terrastodon_excalidraw::CanvasSnapshot;
use cloud_terrastodon_excalidraw::CanvasTitle;
use cloud_terrastodon_ui_shell::shell_checkbox::ShellCheckbox;
use eframe::egui::Align;
use eframe::egui::Button;
use eframe::egui::DragValue;
use eframe::egui::Key;
use eframe::egui::Layout;
use eframe::egui::RichText;
use eframe::egui::TextEdit;
use eframe::egui::Ui;
use eframe::egui::vec2;
use std::path::PathBuf;

#[derive(PartialEq)]
pub(super) struct CanvasExportForm {
    path: String,
    copy_name: String,
    format: CanvasFormat,
    scale: f64,
    embed: bool,
    region: CanvasExportRegion,
    allow_lossy: bool,
}

impl Default for CanvasExportForm {
    fn default() -> Self {
        Self {
            path: String::new(),
            copy_name: String::new(),
            format: CanvasFormat::Excalidraw,
            scale: 1.,
            embed: false,
            region: CanvasExportRegion::All,
            allow_lossy: false,
        }
    }
}

impl CanvasExportForm {
    pub fn copy_menu(
        &mut self,
        ui: &mut Ui,
        ready: bool,
        source: &CanvasSnapshot,
    ) -> Option<CanvasTitle> {
        let mut copy = None;
        ui.menu_button("Copy in CT", |ui| {
            ui.set_min_width(235.);
            ui.strong(format!("Copy revision {}", source.summary.revision.number));
            ui.label("The copy starts a separate history.");
            let suggested = format!("{} (copy)", source.summary.title);
            let input = ui.add(
                TextEdit::singleline(&mut self.copy_name)
                    .hint_text(&suggested)
                    .desired_width(235.),
            );
            let title = CanvasTitle::with_fallback(&self.copy_name, &suggested);
            if let Err(error) = &title {
                ui.colored_label(ui.visuals().error_fg_color, error.to_string());
            }
            let ready = ready && title.is_ok();
            if ui.add_enabled(ready, Button::new("Create copy")).clicked()
                || (ready && input.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)))
            {
                copy = title.ok();
                self.copy_name.clear();
                ui.close();
            }
        });
        copy
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        ready: bool,
        source: &CanvasSnapshot,
        textures: &mut CanvasTextures,
    ) -> Option<(PathBuf, CanvasExportOptions)> {
        ui.add_space(8.);
        let height = ui.available_height().clamp(210., 540.);
        if ui.available_width() >= 520. {
            let width = (ui.available_width() * 0.43).clamp(295., 440.);
            let mut export = None;
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(
                    vec2(width, height),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.strong("File format");
                        let options = self.settings(ui);
                        let valid =
                            !self.is_image() || options.output_view(&source.document).is_ok();
                        export = self
                            .destination(ui, ready && valid, source.summary.revision.number)
                            .map(|path| (path, options));
                    },
                );
                ui.add_space(12.);
                ui.vertical(|ui| self.preview(ui, height - 68., source, textures));
            });
            export
        } else {
            let options = self.settings(ui);
            let valid = !self.is_image() || options.output_view(&source.document).is_ok();
            let export = self.destination(ui, ready && valid, source.summary.revision.number);
            ui.add_space(4.);
            self.preview(ui, 212., source, textures);
            export.map(|path| (path, options))
        }
    }

    fn is_image(&self) -> bool {
        matches!(self.format, CanvasFormat::Png | CanvasFormat::Svg)
    }

    fn preview(
        &self,
        ui: &mut Ui,
        height: f32,
        source: &CanvasSnapshot,
        textures: &mut CanvasTextures,
    ) {
        let options = self.options();
        let doc = &source.document;
        let view = match options.output_view(doc) {
            Ok(view) => view,
            Err(e) if self.is_image() => {
                ui.colored_label(ui.visuals().error_fg_color, format!("{e:#}"));
                return;
            }
            Err(_) => doc.viewport,
        };
        ui.horizontal_wrapped(|ui| {
            ui.strong(format!("Preview  ·  r{}", source.summary.revision.number));
            if self.is_image() {
                let [w, h] = view.size.map(|n| n.ceil() as u32);
                ui.weak(format!("{w} × {h} px"))
                    .on_hover_text(self.region.description());
            } else if self.format == CanvasFormat::JsonCanvas {
                ui.weak("Before JSON Canvas conversion");
            } else {
                let n = source.summary.elements;
                ui.weak(format!(
                    "{n} {}  ·  Full drawing",
                    if n == 1 { "element" } else { "elements" }
                ));
            }
        });
        ui.add_space(6.);
        let width = ui.available_width().max(1.);
        let intended = (width - 16.) * (view.size[1] / view.size[0]) as f32 + 16.;
        let height = (ui.available_height() - 6.).clamp(68., height);
        let (_, frame) = ui.allocate_space(vec2(width, intended.clamp(68., height)));
        ui.painter()
            .rect_filled(frame, 6, ui.visuals().faint_bg_color);
        CanvasPainter::preview(
            ui.make_persistent_id(("canvas-export", source.summary.id)),
            ui.painter(),
            frame.shrink(8.),
            view,
            doc,
            textures,
            options.region.layers(doc),
        );
    }

    pub fn choose_region(&mut self, region: CanvasExportRegion) {
        self.region = region;
        if region == CanvasExportRegion::Selection {
            self.embed = false;
        }
    }

    pub fn choose_format(&mut self, format: CanvasFormat) {
        if self.format == format {
            return;
        }
        self.format = format;
        if !self.path.is_empty() {
            self.path = PathBuf::from(self.path.trim().trim_matches('"'))
                .with_extension(format.extension())
                .display()
                .to_string();
        }
    }

    fn settings(&mut self, ui: &mut Ui) -> CanvasExportOptions {
        ui.horizontal_wrapped(|ui| {
            for format in CanvasFormat::ALL {
                if ui
                    .selectable_label(self.format == format, format.label())
                    .clicked()
                {
                    self.choose_format(format);
                }
            }
        });
        ui.add_space(5.);
        match self.format {
            CanvasFormat::Excalidraw => {
                ui.label("Editable scene with original images and hidden records. CT revision history stays in this profile.");
            }
            CanvasFormat::JsonCanvas => {
                ui.label("Keep the drawing and its .assets folder together. Import with images restores CT originals. Other file references keep their paths.");
                ui.add(ShellCheckbox::new(
                    &mut self.allow_lossy,
                    "Allow approximate shapes, rounded coordinates and rerouted edges",
                ));
            }
            CanvasFormat::Png | CanvasFormat::Svg => {
                ui.horizontal_wrapped(|ui| {
                    for region in CanvasExportRegion::ALL {
                        if ui
                            .selectable_label(self.region == region, region.label())
                            .on_hover_text(region.description())
                            .clicked()
                        {
                            self.choose_region(region);
                        }
                    }
                    ui.add_space(2.);
                    ui.label("Scale");
                    ui.add(
                        DragValue::new(&mut self.scale)
                            .range(0.001..=128.)
                            .speed(0.1)
                            .suffix("×"),
                    );
                });
                if self.region == CanvasExportRegion::Selection {
                    ui.weak("Selected items and their labels only");
                } else {
                    ui.add(ShellCheckbox::new(
                        &mut self.embed,
                        "Embed editable Excalidraw scene",
                    ));
                }
                if self.embed {
                    ui.colored_label(ui.visuals().warn_fg_color,"The complete drawing, deleted records, offscreen content and original assets will be included.");
                } else if self.format == CanvasFormat::Svg {
                    ui.label(
                        "SVG can include cropped-out pixels. Use PNG for visible pixels only.",
                    );
                }
                ui.weak("Fonts and sketch effects may differ.").on_hover_text("Complex SVGs can also look different. Unsupported items appear as outlines. PNG substitutes ? for characters without a glyph. SVG keeps the text.");
            }
        }
        self.options()
    }

    fn options(&self) -> CanvasExportOptions {
        CanvasExportOptions {
            allow_lossy: self.format == CanvasFormat::JsonCanvas && self.allow_lossy,
            region: if self.is_image() {
                self.region
            } else {
                CanvasExportRegion::All
            },
            embed_scene: self.is_image() && self.embed,
            scale: self.is_image().then_some(self.scale),
        }
    }

    fn output_path(&self) -> PathBuf {
        let mut path = PathBuf::from(self.path.trim().trim_matches('"'));
        if !path.as_os_str().is_empty() && path.extension().is_none() {
            path.set_extension(self.format.extension());
        }
        path
    }

    pub fn request(&self) -> Option<(PathBuf, CanvasExportOptions)> {
        let path = self.output_path();
        (CanvasFormat::for_path(&path) == Some(self.format)).then(|| (path, self.options()))
    }

    fn destination(&mut self, ui: &mut Ui, ready: bool, revision: u64) -> Option<PathBuf> {
        ui.add_space(5.);
        ui.label(RichText::new("Destination").strong());
        let hint = format!("New file path ending in .{}", self.format.extension());
        ui.add(
            TextEdit::singleline(&mut self.path)
                .hint_text(hint)
                .desired_width(f32::INFINITY),
        );
        let path = self.output_path();
        let matches = CanvasFormat::for_path(&path) == Some(self.format);
        if !path.as_os_str().is_empty() && !matches {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                "Use an extension matching the selected file format.",
            );
        }
        ui.add_space(6.);
        if ui
            .add_enabled(ready && matches, Button::new(format!("Export r{revision}")))
            .clicked()
        {
            return Some(path);
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn address_tracks_extension_and_only_the_visible_format_options() {
        let mut form = CanvasExportForm {
            path: "  \"Lena's plan\"  ".into(),
            format: CanvasFormat::Png,
            scale: 1.5,
            embed: true,
            region: CanvasExportRegion::View,
            allow_lossy: true,
            ..Default::default()
        };
        assert_eq!(
            form.request(),
            Some((
                "Lena's plan.png".into(),
                CanvasExportOptions {
                    embed_scene: true,
                    region: CanvasExportRegion::View,
                    scale: Some(1.5),
                    allow_lossy: false,
                }
            ))
        );
        form.choose_region(CanvasExportRegion::Selection);
        let selection = form.request().unwrap().1;
        assert_eq!(selection.region, CanvasExportRegion::Selection);
        assert!(!selection.embed_scene);
        form.choose_region(CanvasExportRegion::View);
        assert!(!form.request().unwrap().1.embed_scene);
        form.format = CanvasFormat::JsonCanvas;
        assert_eq!(
            form.request(),
            Some((
                "Lena's plan.canvas".into(),
                CanvasExportOptions {
                    allow_lossy: true,
                    ..Default::default()
                }
            ))
        );
        form.format = CanvasFormat::Excalidraw;
        assert_eq!(
            form.request(),
            Some((
                "Lena's plan.excalidraw".into(),
                CanvasExportOptions::default()
            ))
        );
        form.path = "stale.png".into();
        assert!(form.request().is_none());
        form.path.clear();
        assert!(form.request().is_none());
    }
}
