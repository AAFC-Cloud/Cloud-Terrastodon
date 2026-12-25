use super::CanvasLibrary;
use super::canvas_dialog::CanvasDialog;
use super::canvas_editor::CanvasEditor;
use super::canvas_painter::ACCENT;
use super::canvas_painter::CanvasPainter;
use super::canvas_worker::CanvasWorker;
use crate::file_drag_and_drop::file_drop_position;
use eframe::egui::Align2;
use eframe::egui::Color32;
use eframe::egui::LayerId;
use eframe::egui::Order;
use eframe::egui::Pos2;
use eframe::egui::Rect;
use eframe::egui::Stroke;
use eframe::egui::StrokeKind;
use eframe::egui::TextStyle;
use eframe::egui::Ui;
use std::path::Path;
use std::path::PathBuf;

/// Claim a native file drop only inside this pane. Unsupported files must
/// not fall through and silently register as work directories.
struct CanvasFileDrop {
    position: Pos2,
    paths: Vec<PathBuf>,
}

impl CanvasFileDrop {
    fn take(ui: &Ui, area: Rect, help: &str) -> Option<Self> {
        if ui.input(|i| i.raw.hovered_files.is_empty() && i.raw.dropped_files.is_empty()) {
            return None;
        }
        let area = area.intersect(ui.clip_rect());
        let position = file_drop_position(ui.ctx()).filter(|p| area.contains(*p))?;
        let (hover, paths) = ui.input_mut(|i| {
            let hover = !i.raw.hovered_files.is_empty();
            i.raw.hovered_files.clear();
            let paths = i
                .raw
                .dropped_files
                .drain(..)
                .map(|file| file.path().to_owned())
                .collect::<Vec<_>>();
            (hover, paths)
        });
        if hover {
            let layer = LayerId::new(Order::Foreground, ui.id().with("canvas-native-drop"));
            let paint = ui.ctx().layer_painter(layer).with_clip_rect(area);
            paint.rect_filled(area, 5, Color32::from_black_alpha(174));
            paint.rect_stroke(
                area.shrink(2.),
                5,
                Stroke::new(3., ACCENT),
                StrokeKind::Inside,
            );
            let font = TextStyle::Heading.resolve(ui.style());
            let text = paint.layout(
                help.to_owned(),
                font,
                Color32::WHITE,
                (area.width() - 32.).max(1.),
            );
            let pos = Align2::CENTER_CENTER
                .anchor_size(area.center(), text.size())
                .min;
            paint.galley(pos, text, Color32::WHITE);
        }
        if !paths.is_empty() {
            ui.ctx().request_repaint();
        }
        (!paths.is_empty()).then_some(Self { position, paths })
    }
}

impl CanvasLibrary {
    pub(super) fn drop_drawing(&mut self, ui: &Ui, worker: &CanvasWorker) {
        let Some(files) = CanvasFileDrop::take(
            ui,
            ui.max_rect(),
            "Drop a drawing to import an editable copy",
        ) else {
            return;
        };
        match files.paths.as_slice() {
            [_] if self.job.is_some() => {
                self.error =
                    Some("Wait for the current file to finish, then drop the drawing again.".into())
            }
            [path] => self.import(worker, path.clone()),
            _ => {
                self.error =
                    Some("Drop one drawing at a time. Use Folders to discover a collection.".into())
            }
        }
    }

    pub(super) fn drop_folder(&mut self, ui: &Ui) {
        let Some(files) =
            CanvasFileDrop::take(ui, ui.max_rect(), "Drop a folder, then choose Add folder")
        else {
            return;
        };
        match files.paths.as_slice() {
            [folder] => match folder.to_str() {
                Some(path) => self.folder_path = path.to_owned(),
                None => self.error = Some("Choose a folder with a Unicode path.".into()),
            },
            _ => self.error = Some("Drop one folder at a time.".into()),
        }
    }
}

fn image_path(path: &Path) -> bool {
    path.extension()
        .and_then(|s| s.to_str())
        .is_some_and(|ext| {
            ["png", "jpg", "jpeg"]
                .iter()
                .any(|s| ext.eq_ignore_ascii_case(s))
        })
}

impl CanvasEditor {
    pub(super) fn drop_images(&mut self, ui: &Ui, worker: &CanvasWorker, surface: &CanvasPainter) {
        let Some(files) = CanvasFileDrop::take(ui, surface.area, "Drop PNG or JPEG images here")
        else {
            return;
        };
        if !files.paths.iter().all(|p| image_path(p)) {
            self.error = Some(
                "Drop PNG or JPEG files together. Import editable drawings from Overview.".into(),
            );
            return;
        }
        if self.conflict.is_none()
            && let Some(CanvasDialog::Image { path, .. }) = &mut self.dialog
            && let [file] = files.paths.as_slice()
            && let Some(value) = file.to_str()
        {
            *path = value.to_owned();
            return;
        }
        if self.dialog.is_some()
            || self.gesture.is_some()
            || !self.path.is_empty()
            || self.conflict.is_some()
        {
            self.error = Some("Finish the current edit before dropping images.".into());
            return;
        }
        let at = surface.world(files.position);
        self.image_files(worker, at, files.paths);
        self.focus = true;
    }
}
