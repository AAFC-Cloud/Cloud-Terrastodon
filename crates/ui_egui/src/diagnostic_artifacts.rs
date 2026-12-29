use crate::artifact_preview::ArtifactPreview;
use crate::background_load;
use crate::diagnostic_view::DiagnosticView;
use cloud_terrastodon_cache::ArtifactFailure;
use cloud_terrastodon_cache::ArtifactFilePath;
use eframe::egui::CentralPanel;
use eframe::egui::ComboBox;
use eframe::egui::Panel;
use eframe::egui::ScrollArea;
use eframe::egui::Ui;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;

use std::sync::Arc;
use std::time::Duration;
use url::Url;
use uuid::Uuid;

pub(super) const LIMIT: usize = 32 * 1024 * 1024;

fn open_directory(failure: &ArtifactFailure) -> Result<()> {
    let uri = Url::from_directory_path(failure.checked_directory()?)
        .map_err(|_| eyre!("Cannot convert directory to a local file URL"))?;
    ensure!(uri.host().is_none(), "Only local directories are supported");
    opener::open(format!("vscode://file{}", uri.path()))?;
    Ok(())
}

pub(crate) fn show_artifacts(
    ui: &mut Ui,
    id: Uuid,
    failures: &[&ArtifactFailure],
    view: DiagnosticView,
) {
    ui.label(
        "Inputs and responses may contain sensitive data. Select a file to preview it locally.",
    );
    let selection = ui.make_persistent_id(("attempt", id, format!("{view:?}")));
    let mut index = ui
        .data(|d| d.get_temp::<usize>(selection))
        .unwrap_or_else(|| {
            if let DiagnosticView::Entry { attempt, .. } = view {
                attempt
            } else {
                0
            }
        });
    if failures.len() > 1 {
        ComboBox::from_id_salt(selection)
            .selected_text(format!("Attempt {}", index + 1))
            .show_ui(ui, |ui| {
                for i in 0..failures.len() {
                    ui.selectable_value(&mut index, i, format!("Attempt {}", i + 1));
                }
            });
        ui.data_mut(|d| d.insert_temp(selection, index));
    }
    let Some(&failure) = failures.get(index) else {
        ui.label("No artifacts retained.");
        return;
    };
    let key = selection.with(index);
    if let Some(path) = failure.directory() {
        ui.horizontal_wrapped(|ui| {
            if ui.button("Open in VS Code").clicked() {
                let error = open_directory(failure).err().map(|e| e.to_string());
                ui.data_mut(|d| d.insert_temp(key, error));
            }
            if ui.button("Copy path").clicked() {
                ui.ctx().copy_text(path.display().to_string());
            }
        });
        if let Some(error) = ui.data(|d| d.get_temp::<Option<String>>(key)).flatten() {
            ui.colored_label(ui.visuals().error_fg_color, error);
        }
        ui.collapsing("Directory", |ui| {
            ui.monospace(path.display().to_string());
        });
    }
    let attempt = failure.clone();
    let files = match background_load::load(ui, key, 0, Duration::MAX, move |_| {
        Ok(Arc::new(attempt.files()?))
    }) {
        Ok(Some(files)) => files,
        Ok(None) => {
            ui.spinner();
            return;
        }
        Err(error) => {
            ui.label(format!("Cannot list files. {error}"));
            if ui.button("Retry").clicked() {
                background_load::forget::<Vec<ArtifactFilePath>>(ui.ctx(), key);
            }
            return;
        }
    };

    let jump = match view {
        DiagnosticView::Entry {
            attempt,
            index: row,
        } if attempt == index => Some(row),
        _ => None,
    };
    let slot = key.with("preview");
    let mut file = ui
        .data(|d| d.get_temp::<Option<ArtifactFilePath>>(key))
        .unwrap_or_else(|| {
            jump.and_then(|row| {
                files
                    .iter()
                    .find(|p| p.as_str() == "diagnostics/response.body.json")
                    .or_else(|| {
                        files
                            .iter()
                            .find(|p| p.as_str().ends_with(&format!("/entry.{row}.json")))
                    })
                    .cloned()
            })
        });
    Panel::left(key.with("files"))
        .default_size(220.)
        .resizable(true)
        .show(ui, |ui| {
            ui.strong("Files");
            ScrollArea::vertical().show(ui, |ui| {
                for path in files.iter() {
                    if ui
                        .selectable_label(file.as_ref() == Some(path), path.as_str())
                        .clicked()
                    {
                        file = Some(path.clone());
                    }
                }
            });
        });
    CentralPanel::default().show(ui, |ui| {
        if let Some(path) = file.clone() {
            ui.horizontal_wrapped(|ui| {
                ui.strong(path.as_str());
                if ui.button("Close preview").clicked() {
                    background_load::forget::<ArtifactPreview>(ui.ctx(), slot);
                    file = None;
                }
            });
            if file.is_none() {
                return;
            }
            let attempt = failure.clone();
            let focus = jump.filter(|_| path.as_str() == "diagnostics/response.body.json");
            let viewer = key.with(&path);
            match background_load::load(ui, slot, viewer.value(), Duration::MAX, move |_| {
                Ok(Arc::new(ArtifactPreview::new(
                    &attempt.preview(&path, LIMIT as u64 + 1)?,
                )))
            }) {
                Ok(Some(preview)) => preview.show(ui, viewer, focus),
                Ok(None) => {
                    ui.spinner();
                }
                Err(error) => {
                    ui.label(format!("Cannot preview file. {error}"));
                    if ui.button("Retry").clicked() {
                        background_load::forget::<ArtifactPreview>(ui.ctx(), slot);
                    }
                }
            }
        } else {
            ui.weak("Select a file to preview.");
        }
    });
    ui.data_mut(|d| d.insert_temp(key, file));
}
