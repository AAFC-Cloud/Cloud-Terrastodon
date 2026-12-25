use cloud_terrastodon_excalidraw::CanvasExportOptions;
use cloud_terrastodon_excalidraw::CanvasFormat;
use eframe::egui::Button;
use eframe::egui::DragValue;
use eframe::egui::RichText;
use eframe::egui::TextEdit;
use eframe::egui::Ui;
use std::path::PathBuf;

pub(super) struct CanvasExportForm {
    path: String,
    format: CanvasFormat,
    scale: f64,
    embed: bool,
    current: bool,
    allow_lossy: bool,
}

impl Default for CanvasExportForm {
    fn default() -> Self {
        Self {
            path: String::new(),
            format: CanvasFormat::Excalidraw,
            scale: 1.,
            embed: false,
            current: false,
            allow_lossy: false,
        }
    }
}

impl CanvasExportForm {
    pub fn show(&mut self, ui: &mut Ui, ready: bool) -> Option<(PathBuf, CanvasExportOptions)> {
        ui.set_max_width(670.);
        ui.label(RichText::new("Export drawing").size(22.).strong());
        ui.label("Create a new local file. Existing files are never replaced.");
        ui.add_space(16.);
        ui.label(RichText::new("File format").strong());
        ui.horizontal_wrapped(|ui| {
            for (format, label) in [
                (CanvasFormat::Excalidraw, "Excalidraw"),
                (CanvasFormat::JsonCanvas, "JSON Canvas"),
                (CanvasFormat::Png, "PNG"),
                (CanvasFormat::Svg, "SVG"),
            ] {
                if ui
                    .selectable_value(&mut self.format, format, label)
                    .clicked()
                    && !self.path.is_empty()
                {
                    self.path = PathBuf::from(&self.path)
                        .with_extension(format.extension())
                        .display()
                        .to_string();
                }
            }
        });
        ui.add_space(10.);
        let mut options = CanvasExportOptions::default();
        match self.format {
            CanvasFormat::Excalidraw => {
                ui.label("Editable scene with original images and hidden records. CT revision history stays in this profile.");
            }
            CanvasFormat::JsonCanvas => {
                ui.label("Imported nodes and edges keep their original records. New image files are copied to an adjacent assets folder. Existing file references keep their paths.");
                ui.checkbox(
                    &mut self.allow_lossy,
                    "Allow approximate shapes, rounded coordinates and rerouted edges",
                );
                options.allow_lossy = self.allow_lossy;
            }
            CanvasFormat::Png | CanvasFormat::Svg => {
                ui.checkbox(&mut self.current, "Render only the current viewport");
                ui.horizontal(|ui| {
                    ui.label("Output scale");
                    ui.add(
                        DragValue::new(&mut self.scale)
                            .range(0.001..=128.)
                            .speed(0.1)
                            .suffix("×"),
                    );
                });
                ui.checkbox(&mut self.embed, "Embed editable Excalidraw scene");
                if self.embed {
                    ui.colored_label(ui.visuals().warn_fg_color,"The complete drawing, deleted records, offscreen content and original assets will be included.");
                } else if self.format == CanvasFormat::Svg {
                    ui.label("The SVG can contain an entire image behind a crop. Choose a flat PNG to share just the visible pixels.");
                }
                ui.weak("Fonts, complex SVGs, hand-drawn effects and unsupported elements may look different.");
                options.current_view = self.current;
                options.embed_scene = self.embed;
                options.scale = Some(self.scale);
            }
        }
        ui.add_space(16.);
        ui.label(RichText::new("Destination").strong());
        let hint = format!("New file path ending in .{}", self.format.extension());
        ui.add(
            TextEdit::singleline(&mut self.path)
                .hint_text(hint)
                .desired_width(f32::INFINITY),
        );
        let mut path = PathBuf::from(self.path.trim().trim_matches('"'));
        if !path.as_os_str().is_empty() && path.extension().is_none() {
            path.set_extension(self.format.extension());
        }
        let matches = CanvasFormat::for_path(&path) == Some(self.format);
        if !path.as_os_str().is_empty() && !matches {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                "Use an extension matching the selected file format.",
            );
        }
        ui.add_space(10.);
        if ui
            .add_enabled(ready && matches, Button::new("Export file"))
            .clicked()
        {
            return Some((path, options));
        }
        None
    }
}
