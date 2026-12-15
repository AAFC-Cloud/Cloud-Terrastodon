use cloud_terrastodon_mods::AddProgress;
use eframe::egui::{Frame, Grid, ProgressBar, Ui};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Keep one observation, even if the worker completes many chunks per frame.
#[derive(Clone, Default)]
pub(crate) struct ModProgress(Arc<Mutex<Option<AddProgress>>>);

impl ModProgress {
    pub fn update(&self, progress: &AddProgress) {
        if let Ok(mut latest) = self.0.lock() {
            *latest = Some(progress.clone());
        }
    }

    pub fn show(&self, ui: &mut Ui) {
        ui.ctx().request_repaint_after(Duration::from_millis(100));
        let latest = self.0.lock().ok().and_then(|guard| guard.clone());
        Frame::group(ui.style())
            .inner_margin(12)
            .corner_radius(8)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let Some(p) = latest.filter(|p| p.total_files > 0) else {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(
                            self.0
                                .lock()
                                .ok()
                                .and_then(|p| p.as_ref().map(|p| p.phase))
                                .unwrap_or("Reading registration…"),
                        );
                    });
                    return;
                };
                let elapsed = p.started.elapsed().as_secs_f64().max(0.001);
                ui.horizontal_wrapped(|ui| {
                    ui.strong(p.phase);
                    ui.monospace(&p.file);
                    ui.monospace(format!("{elapsed:>10.1} s elapsed"));
                });
                let fraction = p.bytes as f32 / p.total_bytes.max(1) as f32;
                ui.add(
                    ProgressBar::new(fraction)
                        .show_percentage()
                        .desired_width(ui.available_width()),
                );
                let bytes_left = p.total_bytes.saturating_sub(p.bytes);
                let files_left = p.total_files.saturating_sub(p.files);
                let bytes_per_sec = p.bytes as f64 / elapsed;
                let files_per_sec = p.files as f64 / elapsed;
                Grid::new("mod-progress")
                    .spacing([16.0, 4.0])
                    .show(ui, |ui| {
                        for heading in ["Completed", "Remaining", "Speed", "Phase ETA"] {
                            ui.weak(heading);
                        }
                        ui.end_row();
                        ui.label(format!(
                            "{} / {}",
                            bytes(p.bytes as f64),
                            bytes(p.total_bytes as f64)
                        ));
                        ui.label(bytes(bytes_left as f64));
                        ui.label(format!("{}/s", bytes(bytes_per_sec)));
                        ui.label(eta(bytes_left, bytes_per_sec))
                            .on_hover_text("Estimated from bytes per second");
                        ui.end_row();
                        ui.label(format!("{} / {} files", p.files, p.total_files));
                        ui.label(format!("{files_left} files"));
                        ui.label(format!("{files_per_sec:.2} files/s"));
                        ui.label(eta(files_left as u64, files_per_sec))
                            .on_hover_text("Estimated from files per second");
                        ui.end_row();
                    });
            });
    }
}

fn bytes(mut value: f64) -> String {
    for unit in ["B", "KiB", "MiB", "GiB", "TiB"] {
        if value < 1024.0 || unit == "TiB" {
            return format!("{value:.1} {unit}");
        }
        value /= 1024.0;
    }
    unreachable!()
}

fn eta(remaining: u64, rate: f64) -> String {
    if remaining == 0 {
        return "Done".into();
    }
    if rate <= 0.0 {
        return "Estimating…".into();
    }
    let seconds = (remaining as f64 / rate).ceil() as u64;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

#[test]
fn mods_page_distinguishes_byte_and_file_estimates() {
    assert_eq!(eta(125, 2.0), "1:03");
    assert_eq!(eta(1, 0.0), "Estimating…");
    assert_eq!(eta(0, 0.0), "Done");
    assert_eq!(bytes(1572864.0), "1.5 MiB");
}
