use crate::background_load::launch;
use crate::background_load::receive;
use crate::capture_gui_failure::capture_gui_failure;
use crate::mod_manager::primary;
use crate::mod_progress::ModProgress;
use crate::path_executable::PathExecutable;
use crate::portal_address::format_shell_command;
use crate::reflected_table::ReflectedTable;
use crate::reflected_table_column::ReflectedTableColumn;
use crate::response_tooltip::ResponseTooltip;
#[cfg(windows)]
use crate::sta_apartment::StaApartment;
use cloud_terrastodon_mods::Build;
use cloud_terrastodon_shell::ModAddArgs;
use eframe::egui::Button;
use eframe::egui::Frame;
use eframe::egui::Id;
use eframe::egui::Key;
use eframe::egui::ScrollArea;
use eframe::egui::TextEdit;
use eframe::egui::Ui;
use eyre::Result;
use eyre::WrapErr;
use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use teamy_tracing::DiagnosticReport;
use teamy_tracing::gui::DiagnosticReportView;

#[derive(Default)]
pub(crate) struct AddMod {
    pub cancelled: bool,
    pub progress: ModProgress,
    path: String,
    paths: Vec<PathExecutable>,
    scan: Option<Receiver<Result<Vec<PathExecutable>>>>,
    picker: Option<Receiver<Result<Option<String>>>>,
    inspection: Option<Receiver<Result<Build>>>,
    review: Option<Build>,
    in_place: bool,
    error: Option<DiagnosticReport>,
}

impl AddMod {
    pub fn open(ui: &Ui) -> Self {
        Self {
            scan: Some(launch(ui, || Ok(PathExecutable::scan()))),
            ..Self::default()
        }
    }

    pub fn show(&mut self, ui: &mut Ui, saving: bool) -> Option<(PathBuf, bool, String)> {
        if let Some(result) = receive(&mut self.scan) {
            match result {
                Ok(rows) => self.paths = rows,
                Err(error) => {
                    self.error = Some(capture_gui_failure(error, "Could not list executables"))
                }
            }
        }
        if let Some(result) = receive(&mut self.picker) {
            match result {
                Ok(Some(path)) => {
                    self.path = path;
                    self.error = None;
                }
                Ok(None) => (),
                Err(error) => {
                    self.error = Some(capture_gui_failure(
                        error,
                        "Could not select a mod executable",
                    ))
                }
            }
        }
        if let Some(result) = receive(&mut self.inspection) {
            match result {
                Ok(build) => self.review = Some(build),
                Err(error) => {
                    self.error = Some(capture_gui_failure(
                        error,
                        "Could not inspect the mod build",
                    ))
                }
            }
        }

        ui.horizontal(|ui| {
            ui.weak(if self.review.is_some() {
                "2 of 2   /   Review build"
            } else {
                "1 of 2   /   Choose executable"
            });
            self.cancelled = ui
                .add_enabled(!saving && self.picker.is_none(), Button::new("Cancel"))
                .clicked();
        });
        ui.add_space(6.0);
        if saving || self.inspection.is_some() {
            self.progress.show(ui);
            if saving {
                return None;
            }
        }
        if let Some(build) = &self.review {
            let Some(path) = build.origin.executable() else {
                ui.colored_label(
                    ui.visuals().error_fg_color,
                    "This build has no executable path.",
                );
                if ui.button("Back").clicked() {
                    self.review = None;
                }
                return None;
            };
            let manifest = &build.manifest;
            let mut back = false;
            let mut add = false;
            ScrollArea::vertical().show(ui, |ui| {
                Frame::group(ui.style())
                    .inner_margin(14)
                    .corner_radius(8)
                    .show(ui, |ui| {
                        ui.strong(format!("{}   ·   {}", manifest.provider, manifest.version));
                        ui.label(path.display().to_string());
                        ui.monospace(&build.digest);
                        ui.separator();
                        for descriptor in &manifest.mods {
                            let commands = descriptor
                                .commands
                                .iter()
                                .map(|command| command.name.as_str())
                                .collect::<Vec<_>>();
                            ui.strong(&descriptor.id);
                            ui.label(commands.join(", "));
                        }
                        if !manifest.dependencies.is_empty() {
                            ui.collapsing(
                                format!("Runtime files ({})", manifest.dependencies.len()),
                                |ui| {
                                    for name in manifest.dependencies.keys() {
                                        ui.monospace(name);
                                    }
                                },
                            );
                        }
                    });
                ui.add_space(10.0);
                ui.add_enabled_ui(!saving, |ui| {
                    ui.radio_value(&mut self.in_place, false, "Keep a managed copy");
                    ui.weak("Copy this build and its runtime files into a versioned directory.");
                    ui.radio_value(&mut self.in_place, true, "Track in place");
                    ui.weak("Use the original files. Changing them can suspend this build.");
                    ui.add_space(10.0);
                    ui.label("After adding the build, you can permit and activate it in Mods.");
                    ui.horizontal_wrapped(|ui| {
                        back = ui.button("Back").clicked();
                        add = ui.add(primary("Add build")).clicked();
                        if ui
                            .button("Copy command")
                            .tooltip_above(
                                "Copy the add command with the reviewed digest and storage choice",
                            )
                            .clicked()
                        {
                            let args = ModAddArgs {
                                executable: path.to_owned(),
                                in_place: self.in_place,
                                digest: Some(build.digest.clone()),
                            };
                            match format_shell_command("ct mod add".into(), &args) {
                                Ok(command) => {
                                    self.error = None;
                                    ui.ctx().copy_text(command);
                                }
                                Err(error) => {
                                    self.error = Some(capture_gui_failure(
                                        error,
                                        "Could not format the mod command",
                                    ))
                                }
                            }
                        }
                    });
                    if let Some(error) = &self.error {
                        DiagnosticReportView::new(error).show(ui);
                    }
                });
            });
            if add {
                self.progress = Default::default();
                return Some((path.to_owned(), self.in_place, build.digest.clone()));
            }
            if back {
                self.review = None;
            }
            return None;
        }

        ui.label("Review reads the manifest without running the program.");
        let busy = self.inspection.is_some() || self.picker.is_some();
        let mut inspect = false;
        ui.add_enabled_ui(!busy, |ui| {
            ui.horizontal_wrapped(|ui| {
                let field = ui.add(
                    TextEdit::singleline(&mut self.path)
                        .id(ui.id().with("provider-path"))
                        .hint_text("Name on PATH or full executable path")
                        .desired_width((ui.available_width() - 210.0).clamp(150.0, 600.0)),
                );
                if field.changed() {
                    self.error = None;
                }
                #[cfg(windows)]
                if ui.button("Browse…").clicked() {
                    match open_picker(ui) {
                        Ok(receiver) => self.picker = Some(receiver),
                        Err(error) => {
                            self.error =
                                Some(capture_gui_failure(error, "Could not open the file picker"))
                        }
                    }
                }
                let enter = field.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
                let ready = !self.path.trim().is_empty();
                inspect =
                    ui.add_enabled(ready, primary("Review build")).clicked() || (ready && enter);
            });
            if let Some(error) = &self.error {
                DiagnosticReportView::new(error).show(ui);
            }
            ui.add_space(8.0);
            ui.strong("Executables on PATH");
            let columns = [
                ReflectedTableColumn::new("Executable", "name")
                    .with_width(260.0)
                    .with_row_link(),
                ReflectedTableColumn::new("Full path", "path").with_row_link(),
            ];
            let status = if self.scan.is_some() {
                Some("Reading PATH…")
            } else {
                None
            };
            ReflectedTable::new("provider-executables", &columns)
                .without_selection()
                .with_search_hint("Filter by name or path")
                .with_status(status)
                .show_explorable_with_activation(
                    ui,
                    &self.paths,
                    |row| Id::new(&row.path),
                    &mut std::collections::HashMap::from([(Id::new(&self.path), true)]),
                    |row| {
                        self.path.clone_from(&row.path);
                        self.error = None;
                    },
                );
        });
        if inspect {
            self.error = None;
            let input = self.path.clone();
            self.progress = Default::default();
            let progress = self.progress.clone();
            let span = tracing::info_span!("inspect_mod");
            self.inspection = Some(launch(ui, move || {
                let _entered = span.enter();
                let path = PathExecutable::resolve(&input)?;
                Build::inspect_with_progress(&path, "Checking source files", &mut |p| {
                    progress.update(p)
                })
                .wrap_err_with(|| format!("Could not inspect {}", path.display()))
            }));
        }
        None
    }
}

#[cfg(windows)]
fn open_picker(ui: &Ui) -> Result<Receiver<Result<Option<String>>>> {
    use std::sync::mpsc;
    use std::thread;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow;

    // SAFETY: Query the GUI thread's active window while handling the click.
    // A null handle is also valid for an unowned file dialog.
    let owner = unsafe { GetActiveWindow() } as isize;
    let ctx = ui.ctx().clone();
    let (sender, receiver) = mpsc::channel();
    thread::Builder::new()
        .name("mod-file-picker".into())
        .spawn(move || {
            let _ = sender.send(browse(owner));
            ctx.request_repaint();
        })
        .wrap_err("Could not start the file picker")?;
    Ok(receiver)
}

#[cfg(windows)]
fn browse(owner: isize) -> Result<Option<String>> {
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::UI::Controls::Dialogs::CommDlgExtendedError;
    use windows_sys::Win32::UI::Controls::Dialogs::GetOpenFileNameW;
    use windows_sys::Win32::UI::Controls::Dialogs::OFN_EXPLORER;
    use windows_sys::Win32::UI::Controls::Dialogs::OFN_FILEMUSTEXIST;
    use windows_sys::Win32::UI::Controls::Dialogs::OFN_NOCHANGEDIR;
    use windows_sys::Win32::UI::Controls::Dialogs::OFN_PATHMUSTEXIST;
    use windows_sys::Win32::UI::Controls::Dialogs::OPENFILENAMEW;
    let _apartment = StaApartment::initialize()?;
    let mut path = vec![0_u16; 32_768];
    let filter = "Executables (*.exe, *.cmd, *.bat)\0*.exe;*.cmd;*.bat\0\0"
        .encode_utf16()
        .collect::<Vec<_>>();
    let mut request = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner as HWND,
        lpstrFile: path.as_mut_ptr(),
        nMaxFile: path.len() as u32,
        lpstrFilter: filter.as_ptr(),
        nFilterIndex: 1,
        Flags: OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
        ..Default::default()
    };
    // SAFETY: The request owns no handles. Its writable buffer and double-NUL
    // filter stay alive throughout the synchronous dialog on this thread.
    if unsafe { GetOpenFileNameW(&mut request) } == 0 {
        // SAFETY: Query the dialog error immediately on the calling thread.
        let code = unsafe { CommDlgExtendedError() };
        eyre::ensure!(
            code == 0,
            "File picker failed ({code:#x}). Enter a path instead."
        );
        return Ok(None);
    }
    let len = path.iter().position(|&c| c == 0).unwrap_or(path.len());
    Ok(Some(String::from_utf16(&path[..len])?))
}
