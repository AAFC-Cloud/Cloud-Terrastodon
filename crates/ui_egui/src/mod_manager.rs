use crate::add_mod::AddMod;
use crate::background_load::launch;
use crate::background_load::receive;
use crate::capture_gui_failure::capture_gui_failure;
use crate::format_timestamp;
use crate::mod_details::ModDetails;
use crate::portal_page::PortalPage;
use crate::portal_tab_open::PortalTabOpen;
use crate::portal_tab_target::PortalTabTarget;
use crate::reflected_table::ReflectedTable;
use crate::reflected_table_column::ReflectedTableColumn;
use crate::response_tooltip::ResponseTooltip;
use cloud_terrastodon_mods::Change;
use cloud_terrastodon_mods::InventoryRow;
use cloud_terrastodon_mods::Snapshot;
use cloud_terrastodon_mods::Store;
use cloud_terrastodon_shell::mod_store;
use eframe::egui::Button;
use eframe::egui::Color32;
use eframe::egui::Frame;
use eframe::egui::Id;
use eframe::egui::RichText;
use eframe::egui::Stroke;
use eframe::egui::Ui;
use eframe::egui::Vec2;
use eyre::Result;
use eyre::WrapErr;
use jiff::Timestamp;
use std::collections::HashMap;
use std::sync::mpsc;
#[cfg(test)]
use std::time::Duration;
#[cfg(test)]
use std::time::Instant;
use teamy_tracing::DiagnosticReport;
use teamy_tracing::gui::DiagnosticReportView;

/// UI selections are keyed by the full mod and build identity. Sorting and
/// external upgrades can never transfer a checkmark to a different build.
#[derive(Default)]
pub(crate) struct ModManager {
    #[cfg(test)]
    test_store: Option<std::sync::Arc<Store>>,
    pub(crate) snapshot: Option<std::sync::Arc<Snapshot>>,
    generation: u64,
    checked: HashMap<Id, bool>,
    focus: Option<String>,
    wizard: Option<AddMod>,
    adding: bool,
    added: bool,
    background: Option<mpsc::Receiver<Result<Snapshot>>>,
    error: Option<DiagnosticReport>,
    pending: Option<mpsc::Receiver<Result<Snapshot>>>,
    refreshed: bool,
    replace: Option<String>,
}

impl ModManager {
    pub fn disabled_owner(message: &str) -> Option<&str> {
        let prefix = message.split_once(" mod is ")?.0;
        let owner = prefix.rsplit_once(", but the ")?.1;
        (!owner.is_empty() && !owner.contains(char::is_whitespace)).then_some(owner)
    }

    pub fn focus(&mut self, owner: String) {
        self.wizard = None;
        self.focus = Some(owner);
        self.checked.clear();
        self.refreshed = false;
    }

    fn start(
        &self,
        ui: &Ui,
        action: &'static str,
        task: impl FnOnce(&Store) -> Result<Snapshot> + Send + 'static,
    ) -> mpsc::Receiver<Result<Snapshot>> {
        #[cfg(test)]
        let isolated = self.test_store.clone();
        // Create the span on the caller's thread so the blocking worker
        // retains the GUI action and its parent in the color-eyre report.
        let span = tracing::info_span!("mod_catalogue", action);
        launch(ui, move || {
            span.in_scope(|| {
                #[cfg(test)]
                if let Some(store) = isolated {
                    return task(&store);
                }
                mod_store().and_then(task)
            })
            .wrap_err_with(|| format!("Could not {action}"))
        })
    }

    fn submit(
        &mut self,
        ui: &Ui,
        action: &'static str,
        task: impl FnOnce(&Store) -> Result<Snapshot> + Send + 'static,
    ) {
        if self.pending.is_some() {
            return;
        }
        // A read started before the edit must never overwrite its result.
        self.background = None;
        self.error = None;
        self.pending = Some(self.start(ui, action, task));
    }

    fn accept(&mut self, result: Result<Snapshot>) {
        self.refreshed = true;
        match result {
            Ok(snapshot) => {
                self.checked
                    .retain(|id, _| snapshot.rows.iter().any(|row| Id::new(&row.key) == *id));
                self.snapshot = Some(std::sync::Arc::new(snapshot));
            }
            Err(error) => {
                self.error = Some(capture_gui_failure(error, "Mod catalogue operation failed"))
            }
        }
    }

    fn poll(&mut self) {
        if let Some(result) = receive(&mut self.pending) {
            self.finish_action(result);
        } else if let Some(result) = receive(&mut self.background) {
            self.accept(result);
        }
    }

    fn finish_action(&mut self, result: Result<Snapshot>) {
        if std::mem::take(&mut self.adding) && result.is_ok() {
            self.added = true;
            self.wizard = None;
            self.focus = None;
            self.checked.clear();
        }
        self.accept(result);
    }

    fn refresh(&mut self, ui: &Ui) {
        let generation = Store::generation();
        if self.pending.is_none()
            && self.background.is_none()
            && (!self.refreshed || self.generation != generation)
        {
            self.generation = generation;
            self.background = Some(self.start(ui, "load the mod catalogue", Store::snapshot));
        }
    }

    pub(crate) fn show_catalogue_status(&self, ui: &mut Ui) {
        if let Some(error) = &self.error {
            DiagnosticReportView::new(error).show(ui);
        } else if !cloud_terrastodon_shell::host_catalogue_enabled() {
            ui.weak("Provider catalogue disabled.");
        } else {
            ui.weak("Loading provider catalogue…");
        }
    }
    pub fn inventory(&mut self, ui: &Ui) -> Option<&Snapshot> {
        if !cloud_terrastodon_shell::host_catalogue_enabled() {
            return None;
        }
        self.poll();
        self.refresh(ui);
        self.snapshot.as_deref()
    }

    /// Prominent Home-page callout whenever built-in or external mods need updating.
    pub(crate) fn home_update_banner(&mut self, ui: &mut Ui) -> Option<PortalTabOpen> {
        #[cfg(test)]
        let enabled =
            self.test_store.is_some() || cloud_terrastodon_shell::host_catalogue_enabled();
        #[cfg(not(test))]
        let enabled = cloud_terrastodon_shell::host_catalogue_enabled();
        if !enabled {
            return None;
        }
        self.poll();
        self.refresh(ui);
        let snapshot = self.snapshot.clone()?;
        let attention = snapshot.attention();
        if !attention.needs_update() {
            return None;
        }
        let busy = self.pending.is_some();
        let mut builtins = None;
        let mut open = None;
        let warn = ui.visuals().warn_fg_color;
        Frame::new()
            .fill(warn.gamma_multiply(0.10))
            .stroke(Stroke::new(1.0, warn.gamma_multiply(0.45)))
            .corner_radius(8)
            .inner_margin(12)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Mod updates available").strong().color(warn));
                    let mut parts = Vec::new();
                    if attention.builtin_updates > 0 {
                        parts.push(format!("{} built-in", attention.builtin_updates));
                    }
                    if attention.external_updates > 0 {
                        parts.push(format!("{} external ready", attention.external_updates));
                    }
                    if attention.missing_selected_external > 0 {
                        parts.push(format!(
                            "{} external changed on disk",
                            attention.missing_selected_external
                        ));
                    }
                    ui.label(parts.join(" · "));
                });
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    if attention.builtin_updates > 0 {
                        builtins = Self::update_builtins(ui, &snapshot, busy);
                    }
                    open = PortalTabOpen::from_navigation_response(
                        &ui.add(primary("Update mods")),
                        || PortalTabTarget::Page(PortalPage::Mods),
                    );
                });
            });
        if let Some((action, edits)) = builtins {
            self.submit(ui, action, move |store| store.change(&edits));
        }
        ui.add_space(16.0);
        open
    }

    fn update_builtins(
        ui: &mut Ui,
        snapshot: &Snapshot,
        busy: bool,
    ) -> Option<(&'static str, Vec<Change>)> {
        let mut edits = Vec::new();
        let updates = snapshot.builtin_updates().collect::<Vec<_>>();
        if updates.is_empty() {
            let shipped: Vec<_> = snapshot
                .rows
                .iter()
                .filter(|r| {
                    r.present
                        && !snapshot
                            .rows
                            .iter()
                            .any(|row| row.id == r.id && row.selected)
                        && snapshot.catalogue.resolve(&r.key).is_ok_and(|(b, _)| {
                            matches!(b.origin, cloud_terrastodon_mods::Origin::BuiltIn)
                        })
                })
                .collect();
            if !shipped.is_empty() {
                if ui
                    .add_enabled(!busy, Button::new("Enable built-ins"))
                    .tooltip_ui_above(|ui| {
                        ui.strong("Permit and activate shipped built-ins");
                        for row in &shipped {
                            ui.label(&row.id);
                        }
                    })
                    .clicked()
                {
                    for row in shipped {
                        edits.extend([
                            Change::Permit(row.key.clone()),
                            Change::Activate(row.key.clone()),
                        ]);
                    }
                    return Some(("enable built-ins", edits));
                }
                return None;
            }
        }
        let update = ui.add_enabled(
            !busy && !updates.is_empty(),
            Button::new("Update built-ins").corner_radius(6),
        );
        if updates.is_empty() {
            update.disabled_tooltip_above(
                "No selected built-ins need to move to this Cloud Terrastodon build.",
            );
        } else if update
            .tooltip_ui_above(|ui| {
                ui.strong("Permit and activate on this Cloud Terrastodon build");
                for (_, row) in &updates {
                    ui.label(&row.id);
                }
                ui.weak("Keeps previous permits. Disabled and external mods stay unchanged.");
            })
            .clicked()
        {
            for (previous, current) in updates {
                // Deactivate also guards against a concurrent selection change.
                edits.push(Change::Deactivate(previous.to_owned()));
                edits.push(Change::Permit(current.key.clone()));
                edits.push(Change::Activate(current.key.clone()));
            }
            return Some(("update built-ins", edits));
        }
        None
    }

    /// Sending requires the same active help route that the model uses for discovery.
    pub(crate) fn chat_ready(&mut self, ui: &mut Ui) -> (bool, Option<PortalTabOpen>) {
        if !cloud_terrastodon_shell::host_catalogue_enabled() {
            return (true, None);
        }
        self.poll();
        self.refresh(ui);
        let busy = self.pending.is_some();
        if let Some(snapshot) = &self.snapshot
            && snapshot.active().any(|(_, descriptor)| {
                descriptor
                    .commands
                    .iter()
                    .any(|cmd| cmd.spellings().any(|name| name == "help"))
            })
        {
            return (true, None);
        }
        if self.snapshot.is_none() && self.error.is_none() {
            self.show_catalogue_status(ui);
            return (false, None);
        }
        if let Some(error) = &self.error {
            DiagnosticReportView::new(error).show(ui);
        }
        let mut builtins = None;
        let mut open = None;
        ui.horizontal_wrapped(|ui| {
            if let Some(snapshot) = &self.snapshot {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    "No active mod provides help. Enable the shipped shell mod before sending.",
                );
                builtins = Self::update_builtins(ui, snapshot, busy);
            }
            open = PortalTabOpen::from_navigation_response(&ui.button("Go to Mods"), || {
                PortalTabTarget::Page(PortalPage::Mods)
            });
        });
        if let Some((action, edits)) = builtins {
            self.submit(ui, action, move |store| store.change(&edits));
        }
        (false, open)
    }

    pub fn show_version(&mut self, ui: &mut Ui, key: &str) {
        self.poll();
        self.refresh(ui);
        if let Some(snapshot) = &self.snapshot {
            ModDetails(snapshot).page(ui, key);
        } else {
            self.show_catalogue_status(ui);
        }
    }

    pub fn show(&mut self, ui: &mut Ui, target: &PortalTabTarget) -> Option<PortalTabOpen> {
        if let PortalTabTarget::ModVersion(key) = target {
            self.show_version(ui, key);
            return None;
        }

        self.poll();
        if matches!(target, PortalTabTarget::ModAdd) {
            if std::mem::take(&mut self.added) {
                return Some(PortalTabOpen::Current(PortalTabTarget::Page(
                    PortalPage::Mods,
                )));
            }
            self.wizard.get_or_insert_with(|| AddMod::open(ui));
        } else {
            self.refresh(ui);
        }
        let busy = self.pending.is_some();
        if let Some(error) = &self.error
            && (self.snapshot.is_some() || matches!(target, PortalTabTarget::ModAdd))
        {
            DiagnosticReportView::new(error).show(ui);
            if ui.button("Dismiss").clicked() {
                self.error = None;
            }
        }
        if matches!(target, PortalTabTarget::ModAdd)
            && let Some(wizard) = &mut self.wizard
        {
            let request = ui.push_id("add-mod", |ui| wizard.show(ui, busy)).inner;
            if wizard.cancelled {
                self.wizard = None;
                self.error = None;
                return Some(PortalTabOpen::Current(PortalTabTarget::Page(
                    PortalPage::Mods,
                )));
            } else if let Some((path, in_place, digest)) = request {
                self.adding = true;
                let progress = wizard.progress.clone();
                self.submit(ui, "add the mod build", move |store| {
                    store.add_with_progress(&path, in_place, Some(&digest), |p| progress.update(p))
                });
            }
            return None;
        }
        let mut add = None;
        let mut discover = false;
        let mut prune = false;
        let mut builtins = None;
        let mut edits = Vec::new();
        let mut custom_action: Option<&'static str> = None;
        let attention = self.snapshot.as_deref().map(Snapshot::attention);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().button_padding = Vec2::new(12.0, 6.0);
            let button = ui.add_enabled(!busy, primary("Add mod"));
            add = PortalTabOpen::from_navigation_response(&button, || PortalTabTarget::ModAdd);
            if ui
                .add_enabled(!busy, Button::new("Refresh").corner_radius(6))
                .tooltip_above("Reload the catalogue and scan known sources for rebuilt binaries")
                .clicked()
            {
                self.error = None;
                discover = true;
            }
            discover |= ui
                .add_enabled(!busy, Button::new("Check for updates").corner_radius(6))
                .tooltip_above("Inspect known sources and matching names on PATH")
                .clicked();
            if let Some(snapshot) = &self.snapshot {
                let pending_builtins = attention.as_ref().is_some_and(|a| a.builtin_updates > 0);
                if !pending_builtins {
                    builtins = Self::update_builtins(ui, snapshot, busy);
                }
                let prunable = attention
                    .as_ref()
                    .map_or(0, |summary| summary.prunable_builds);
                let prune_label = if prunable > 0 {
                    format!("Prune stale ({prunable})")
                } else {
                    "Prune stale".to_owned()
                };
                let prune_button = ui.add_enabled(
                    !busy && prunable > 0,
                    Button::new(prune_label).corner_radius(6),
                );
                if prunable == 0 {
                    prune_button.disabled_tooltip_above(
                        "No unselected absent or superseded builds to prune.",
                    );
                } else if prune_button
                    .tooltip_above(format!(
                        "Forget {prunable} unselected absent or superseded registration(s) without deleting files"
                    ))
                    .clicked()
                {
                    prune = true;
                }
                let active = snapshot.rows.iter().filter(|row| row.active).count();
                ui.weak(format!(
                    "{active} active   /   {} builds",
                    snapshot.rows.len()
                ));
            }
        });
        if add.is_some() {
            return add;
        }
        if let Some(snapshot) = &self.snapshot
            && let Some(summary) = &attention
            && summary.needs_update()
        {
            ui.add_space(6.0);
            let warn = ui.visuals().warn_fg_color;
            Frame::new()
                .fill(warn.gamma_multiply(0.10))
                .stroke(Stroke::new(1.0, warn.gamma_multiply(0.45)))
                .corner_radius(8)
                .inner_margin(10)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new("Updates need review").strong().color(warn));
                    if summary.builtin_updates > 0 {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(format!(
                                "{} selected built-in mod(s) can move to this Cloud Terrastodon build.",
                                summary.builtin_updates
                            ));
                            builtins = Self::update_builtins(ui, snapshot, busy);
                        });
                    }
                    let external_updates = snapshot.external_updates();
                    if !external_updates.is_empty() {
                        let names = external_updates
                            .iter()
                            .map(|(old, _)| old.id.as_str())
                            .collect::<Vec<_>>()
                            .join(", ");
                        ui.horizontal_wrapped(|ui| {
                            ui.label(format!(
                                "{} external mod(s) have newer builds ready: {names}",
                                external_updates.len()
                            ));
                            if ui
                                .add_enabled(
                                    !busy,
                                    Button::new(format!(
                                        "Permit & update external ({})",
                                        external_updates.len()
                                    ))
                                    .corner_radius(6),
                                )
                                .tooltip_ui_above(|ui| {
                                    ui.strong("Permit and switch to the latest discovered build");
                                    for (old, newest) in &external_updates {
                                        let short_digest = newest
                                            .key
                                            .split_once('@')
                                            .map(|(_, digest)| &digest[..digest.len().min(12)])
                                            .unwrap_or(&newest.key);
                                        ui.label(format!(
                                            "{}: {} → {} ({short_digest})",
                                            old.id, old.version, newest.version
                                        ));
                                    }
                                })
                                .clicked()
                            {
                                for (old, newest) in &external_updates {
                                    edits.push(Change::Deactivate(old.key.clone()));
                                    edits.push(Change::Permit(newest.key.clone()));
                                    edits.push(Change::Activate(newest.key.clone()));
                                }
                                custom_action = Some("update external mods");
                            }
                        });
                    }
                    let missing_external = snapshot.missing_selected_external();
                    if !missing_external.is_empty() {
                        let names = missing_external
                            .iter()
                            .map(|row| row.id.as_str())
                            .collect::<Vec<_>>()
                            .join(", ");
                        ui.horizontal_wrapped(|ui| {
                            ui.label(format!(
                                "{} selected external mod(s) changed on disk: {names}",
                                missing_external.len()
                            ));
                            if ui
                                .add_enabled(
                                    !busy,
                                    Button::new("Scan rebuilt mods").corner_radius(6),
                                )
                                .tooltip_above(
                                    "Inspect known source executables on disk for rebuilt versions",
                                )
                                .clicked()
                            {
                                discover = true;
                            }
                        });
                    }
                });
        }
        ui.add_space(5.0);
        legend(ui);
        ui.add_space(4.0);
        if let Some(snapshot) = &self.snapshot {
            if let Some(owner) = self.focus.clone() {
                ui.horizontal(|ui| {
                    ui.label(format!("Showing versions of {owner}"));
                    if ui.button("Show all").clicked() {
                        self.focus = None;
                    }
                });
            }
            let visible = snapshot
                .rows
                .iter()
                .filter(|row| self.focus.as_ref().is_none_or(|id| id == &row.id))
                .collect::<Vec<_>>();
            let selected = visible
                .iter()
                .copied()
                .filter(|row| self.checked.get(&Id::new(&row.key)) == Some(&true))
                .collect::<Vec<_>>();
            let all_selected_present =
                !selected.is_empty() && selected.iter().all(|row| row.present);
            const ABSENT_PERMIT_HINT: &str = "Absent or changed builds cannot be permitted or activated. Click Refresh to scan rebuilt executables, or Prune stale to remove old builds.";
            ui.horizontal_wrapped(|ui| {
                ui.add_sized(
                    [92.0, 24.0],
                    eframe::egui::Label::new(format!("{} checked", selected.len())),
                );
                for (label, change) in [
                    ("Permit", Change::Permit as fn(String) -> Change),
                    ("Activate", Change::Activate),
                ] {
                    let response =
                        ui.add_enabled(!busy && all_selected_present, Button::new(label));
                    if !selected.is_empty() && !all_selected_present {
                        response.disabled_tooltip_above(ABSENT_PERMIT_HINT);
                    } else if response.clicked() {
                        edits.extend(selected.iter().map(|r| change(r.key.clone())));
                    }
                }
                ui.add_enabled_ui(!busy && !selected.is_empty(), |ui| {
                    for (label, change) in [
                        ("Deactivate", Change::Deactivate as fn(String) -> Change),
                        ("Revoke", Change::Revoke),
                        ("Remove", Change::Remove),
                    ] {
                        if ui.button(label).clicked() {
                            edits.extend(selected.iter().map(|r| change(r.key.clone())));
                        }
                    }
                });
                let permit_activate = ui.add_enabled(
                    !busy && all_selected_present,
                    Button::new("Permit and activate"),
                );
                if !selected.is_empty() && !all_selected_present {
                    permit_activate.disabled_tooltip_above(ABSENT_PERMIT_HINT);
                } else if permit_activate.clicked() {
                    for row in &selected {
                        edits.push(Change::Permit(row.key.clone()));
                        edits.push(Change::Activate(row.key.clone()));
                    }
                }
                let single = match selected.as_slice() {
                    [row] if !busy => Some(*row),
                    _ => None,
                };
                if let Some(old) = &self.replace {
                    if ui
                        .add_enabled(
                            single.is_some_and(|r| r.present && r.permitted && &r.key != old),
                            Button::new("Replace and activate"),
                        )
                        .tooltip_above(format!(
                            "Deactivate {old} and activate the checked build in one change"
                        ))
                        .clicked()
                        && let Some(row) = single
                    {
                        edits.extend([
                            Change::Deactivate(old.clone()),
                            Change::Activate(row.key.clone()),
                        ]);
                        self.replace = None;
                    }
                    if ui.button("Cancel replacement").clicked() {
                        self.replace = None;
                    }
                } else if ui
                    .add_enabled(
                        single.is_some_and(|row| row.selected),
                        Button::new("Mark for replacement"),
                    )
                    .tooltip_above("Mark the selected build, then check its permitted replacement")
                    .clicked()
                    && let Some(row) = single
                {
                    self.replace = Some(row.key.clone());
                }
                if ui.button("Clear selection").clicked() {
                    self.checked.clear();
                }
            });
            let columns = [
                ReflectedTableColumn::new("Mod", "id")
                    .with_row_link()
                    .with_navigation(|row| {
                        Some(PortalTabOpen::Current(PortalTabTarget::ModVersion(
                            row.get::<InventoryRow>()?.key.clone(),
                        )))
                    })
                    .with_width(170.0)
                    .groupable(),
                ReflectedTableColumn::new("Version", "version").with_width(100.0),
                ReflectedTableColumn::new("Added on", "added_on")
                    .with_header_hint("When this build was registered, in UTC.")
                    .with_cell_renderer(|ui, cell| {
                        if let Some(&time) = cell.get::<Timestamp>() {
                            ui.label(format_timestamp(time));
                        }
                    })
                    .with_width(175.0),
                ReflectedTableColumn::new("Present", "present")
                    .with_header_hint(PRESENT_HINT)
                    .with_cell_renderer(status_badge)
                    .with_width(100.0),
                ReflectedTableColumn::new("Permitted", "permitted")
                    .with_header_hint(PERMITTED_HINT)
                    .with_cell_renderer(status_badge)
                    .with_width(100.0),
                ReflectedTableColumn::new("Selected", "selected")
                    .with_header_hint(SELECTED_HINT)
                    .with_cell_renderer(status_badge)
                    .with_width(100.0),
                ReflectedTableColumn::new("Active", "active")
                    .with_header_hint(ACTIVE_HINT)
                    .with_cell_renderer(status_badge)
                    .with_width(100.0),
                ReflectedTableColumn::new("Issue", "issue").with_width(220.0),
                ReflectedTableColumn::new("Provider", "provider").groupable(),
                ReflectedTableColumn::new("Origin", "origin").with_width(240.0),
                ReflectedTableColumn::new("Build", "key").with_width(280.0),
            ];
            let open = ReflectedTable::new("mod-versions", &columns)
                .initially_grouped_by("provider")
                .with_status(busy.then_some("Updating catalogue…"))
                .with_search_hint("Search builds")
                .show_explorable_with_details(
                    ui,
                    visible,
                    |r| Id::new(&r.key),
                    &mut self.checked,
                    |_| {},
                    &mut ModDetails(snapshot),
                );
            if open.is_some() {
                return open;
            }
        } else {
            self.show_catalogue_status(ui);
        }
        if discover {
            self.submit(ui, "check for mod updates", Store::discover);
        } else if prune {
            self.submit(ui, "prune stale mod builds", Store::prune);
        } else if let Some((action, edits)) = builtins {
            self.submit(ui, action, move |store| store.change(&edits));
        } else if !edits.is_empty() {
            self.submit(
                ui,
                custom_action.unwrap_or("apply the selected mod changes"),
                move |store| store.change(&edits),
            );
        }
        None
    }
}

pub(crate) fn primary(label: &'static str) -> Button<'static> {
    Button::new(RichText::new(label).strong().color(Color32::WHITE))
        .fill(Color32::from_rgb(13, 106, 110))
        .corner_radius(7)
        .min_size(Vec2::new(96.0, 28.0))
}

const PRESENT_HINT: &str = "The executable and declared runtime files match this build.";
const PERMITTED_HINT: &str = "You have approved this exact build for use.";
const SELECTED_HINT: &str = "The version chosen for this mod, even when its files are missing.";
const ACTIVE_HINT: &str = "Ready to use. Commands may still ask for permission.";

fn accent(ui: &Ui) -> Color32 {
    if ui.visuals().dark_mode {
        Color32::from_rgb(104, 216, 202)
    } else {
        Color32::from_rgb(5, 97, 98)
    }
}

fn status_badge(ui: &mut Ui, cell: crate::reflected_value::ReflectedValue<'_>) {
    let Some(&enabled) = cell.get::<bool>() else {
        ui.weak("—");
        return;
    };
    let color = if enabled {
        accent(ui)
    } else {
        ui.visuals().weak_text_color()
    };
    Frame::new()
        .fill(color.gamma_multiply(if enabled { 0.15 } else { 0.06 }))
        .corner_radius(9)
        .inner_margin(eframe::egui::Margin::symmetric(9, 2))
        .show(ui, |ui| {
            ui.label(
                RichText::new(if enabled { "Yes" } else { "No" })
                    .color(color)
                    .small()
                    .strong(),
            );
        });
}

fn legend(ui: &mut Ui) {
    let accent = accent(ui);
    Frame::new()
        .fill(accent.gamma_multiply(0.09))
        .inner_margin(10)
        .corner_radius(8)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                for (name, meaning, tip) in [
                    ("Present", "Files match", PRESENT_HINT),
                    ("Permitted", "Build approved", PERMITTED_HINT),
                    ("Selected", "Remembered choice", SELECTED_HINT),
                    ("Active", "Available in the shell", ACTIVE_HINT),
                ] {
                    let mut label = eframe::egui::text::LayoutJob::default();
                    for part in [
                        RichText::new(name).strong().color(accent),
                        RichText::new(format!("  {meaning}    ")),
                    ] {
                        part.append_to(
                            &mut label,
                            ui.style(),
                            Default::default(),
                            eframe::egui::Align::Center,
                        );
                    }
                    ui.label(label).tooltip_above(tip);
                }
            });
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_mods::InventoryRow;
    use eframe::egui::Context;
    use eframe::egui::Event;
    use eframe::egui::Modifiers;
    use eframe::egui::OutputCommand;
    use eframe::egui::PointerButton;
    use eframe::egui::Pos2;
    use eframe::egui::RawInput;
    use eframe::egui::Rect;
    use eframe::egui::Shape;
    use eframe::egui::Vec2;

    fn draw_page(
        page: &mut ModManager,
        context: &Context,
        mut events: Vec<Event>,
        modifiers: Modifiers,
    ) -> eframe::egui::FullOutput {
        page.refreshed = true;
        page.generation = Store::generation();
        events.insert(0, Event::ModifiersChanged(modifiers));
        let mut frame = context.run_ui(
            RawInput {
                events,
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1660., 800.))),
                ..Default::default()
            },
            |ui| {
                let route = Id::new("test-route");
                let target = ui
                    .data(|d| d.get_temp::<PortalTabTarget>(route))
                    .unwrap_or(PortalTabTarget::Page(PortalPage::Mods));
                if let Some(PortalTabOpen::Current(next)) = page.show(ui, &target) {
                    if let PortalTabTarget::ModVersion(key) = &next {
                        ui.data_mut(|d| d.insert_temp(Id::new("opened-build"), key.clone()));
                    }
                    ui.data_mut(|d| d.insert_temp(route, next));
                }
            },
        );
        frame.textures_delta.clear();
        frame
    }

    fn text_pos(frame: &eframe::egui::FullOutput, label: &str) -> Pos2 {
        frame
            .shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                Shape::Text(text) if text.galley.text() == label => {
                    Some(text.visual_bounding_rect().center())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("missing {label}"))
    }

    fn click_output(
        page: &mut ModManager,
        context: &Context,
        label: &str,
        modifiers: Modifiers,
    ) -> Vec<OutputCommand> {
        draw_page(page, context, vec![], modifiers);
        let frame = draw_page(page, context, vec![], modifiers);
        let pos = text_pos(&frame, label);
        let mut click = |pressed| {
            draw_page(
                page,
                context,
                vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers,
                    },
                ],
                modifiers,
            )
        };
        click(true);
        click(false).platform_output.commands
    }

    fn click_row(page: &mut ModManager, context: &Context, label: &str, modifiers: Modifiers) {
        click_output(page, context, label, modifiers);
        if let Some(rx) = page.pending.take() {
            page.finish_action(rx.recv_timeout(Duration::from_secs(30)).unwrap());
        }
    }

    #[tokio::test]
    async fn mods_page_add_is_a_local_tab_visit() {
        use crate::portal_tabs::PortalTabs;
        let mut tabs = PortalTabs::default();
        let list = PortalTabTarget::Page(PortalPage::Mods);
        tabs.navigate_current(list.clone());
        let other = tabs.open_background(list.clone());
        let mut page = ModManager::default();
        let context = Context::default();
        click_row(&mut page, &context, "Add mod", Modifiers::NONE);
        let next = context
            .data(|d| d.get_temp::<PortalTabTarget>(Id::new("test-route")))
            .unwrap();
        assert!(tabs.navigate_current(next));
        assert_eq!(tabs.active(), &PortalTabTarget::ModAdd);
        assert_eq!(tabs.tab(other).unwrap().target(), &list);
        assert!(tabs.back());
        assert_eq!(tabs.active(), &list);
        assert!(tabs.forward());
        assert_eq!(tabs.active(), &PortalTabTarget::ModAdd);
        // A saved add draft must never override the current route.
        page.wizard = Some(AddMod::default());
        context.data_mut(|d| d.insert_temp(Id::new("test-route"), list));
        let frame = draw_page(&mut page, &context, vec![], Modifiers::NONE);
        text_pos(&frame, "Check for updates");
    }

    #[tokio::test]
    async fn mods_page_background_refresh_keeps_add_input_focused() {
        let context = Context::default();
        let (tx, rx) = mpsc::channel();
        let mut page = ModManager {
            background: Some(rx),
            ..Default::default()
        };
        click_row(&mut page, &context, "Add mod", Modifiers::NONE);
        assert_eq!(
            context.data(|d| d.get_temp::<PortalTabTarget>(Id::new("test-route"))),
            Some(PortalTabTarget::ModAdd)
        );
        // Avoid depending on the machine's PATH in the headless test.
        page.wizard = Some(AddMod::default());
        click_row(
            &mut page,
            &context,
            "Name on PATH or full executable path",
            Modifiers::NONE,
        );
        let focused = context.memory(|m| m.focused()).unwrap();
        let draw = |page: &mut ModManager, input: &str| {
            let frame = draw_page(
                page,
                &context,
                vec![Event::Text(input.into())],
                Modifiers::NONE,
            );
            assert!(context.memory(|m| m.has_focus(focused)));
            frame
        };
        let before = draw(&mut page, "teamy");
        tx.send(Ok(Snapshot {
            catalogue: Default::default(),
            rows: vec![],
        }))
        .unwrap();
        let after = draw(&mut page, "-tts");
        assert_eq!(
            text_pos(&before, "Review build"),
            text_pos(&after, "Review build")
        );
        text_pos(&after, "teamy-tts");
        assert!(page.background.is_none());
        click_row(&mut page, &context, "Cancel", Modifiers::NONE);
        assert!(page.wizard.is_none());
    }

    fn fixture_host() -> cloud_terrastodon_mods::Build {
        use cloud_terrastodon_ctmp::Command;
        use cloud_terrastodon_ctmp::Manifest;
        use cloud_terrastodon_ctmp::ModDescriptor;
        use cloud_terrastodon_ctmp::PROTOCOL;
        use cloud_terrastodon_ctmp::digest;
        use cloud_terrastodon_mods::Build;
        use cloud_terrastodon_mods::Origin;
        Build {
            origin: Origin::BuiltIn,
            digest: digest(b"fixture"),
            manifest: Manifest {
                protocol: PROTOCOL,
                provider: "host".into(),
                version: "fixture".into(),
                mods: ["standard", "alternate"]
                    .map(|name| ModDescriptor {
                        id: name.into(),
                        commands: vec![Command::new("select", &[])],
                        things: Default::default(),
                    })
                    .to_vec(),
                dependencies: Default::default(),
            },
        }
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn mods_page_reviews_and_adds_a_managed_build_without_permitting_it() -> Result<()> {
        let root = tempfile::tempdir()?;
        let candidate = root.path().join("test provider.exe");
        std::fs::copy(std::env::current_exe()?, &candidate)?;
        let mut manifest = fixture_host().manifest;
        manifest.provider = "example".into();
        manifest.mods.truncate(1);
        manifest.mods[0].id = "example".into();
        manifest.embed(&candidate)?;
        let store = std::sync::Arc::new(Store::new(root.path().join("mods"), fixture_host())?);
        let mut page = ModManager {
            test_store: Some(store.clone()),
            wizard: Some(AddMod::default()),
            ..Default::default()
        };
        let context = Context::default();
        context.data_mut(|d| d.insert_temp(Id::new("test-route"), PortalTabTarget::ModAdd));
        let click = |page: &mut ModManager, text| click_row(page, &context, text, Modifiers::NONE);
        click(&mut page, "Name on PATH or full executable path");
        draw_page(
            &mut page,
            &context,
            vec![Event::Text(candidate.display().to_string())],
            Modifiers::NONE,
        );
        click(&mut page, "Review build");
        let start = Instant::now();
        loop {
            let output = draw_page(&mut page, &context, vec![], Modifiers::NONE);
            if output.shapes.iter().any(
                |shape| matches!(&shape.shape, Shape::Text(t) if t.galley.text() == "Add build"),
            ) {
                break;
            }
            assert!(
                start.elapsed() < Duration::from_secs(30),
                "review did not finish"
            );
            std::thread::sleep(Duration::from_millis(15));
        }
        let digest = cloud_terrastodon_ctmp::file_digest(&candidate)?;
        for in_place in [false, true] {
            if in_place {
                click(&mut page, "Track in place");
            }
            let output = click_output(&mut page, &context, "Copy command", Modifiers::NONE);
            let copied = output
                .iter()
                .find_map(|command| match command {
                    OutputCommand::CopyText(text) => Some(text),
                    _ => None,
                })
                .expect("copy the reviewed add command");
            assert!(copied.starts_with("ct mod add "), "{copied}");
            assert!(copied.contains("test provider.exe'"), "{copied}");
            assert!(copied.contains(&format!("--digest {digest}")), "{copied}");
            assert_eq!(copied.contains("--in-place"), in_place, "{copied}");
        }
        click(&mut page, "Keep a managed copy");
        assert_eq!(store.snapshot()?.rows.len(), 2);
        click(&mut page, "Add build");
        assert!(page.wizard.is_none(), "{:?}", page.error);
        let snapshot = store.snapshot()?;
        let row = snapshot
            .rows
            .iter()
            .find(|row| row.id == "example")
            .unwrap();
        assert!(row.present && !row.permitted && !row.selected && !row.active);
        assert!(matches!(
            snapshot.catalogue.resolve(&row.key)?.0.origin,
            cloud_terrastodon_mods::Origin::Managed { .. }
        ));
        Ok(())
    }

    #[tokio::test]
    async fn fresh_profile_can_enable() -> Result<()> {
        let root = tempfile::tempdir()?;
        let mut host = fixture_host();
        host.manifest.mods[1].commands = vec![cloud_terrastodon_ctmp::Command::new("help", &[])];
        let key = host.key("standard");
        let store = std::sync::Arc::new(Store::new(root.path().into(), host)?);
        let mut page = ModManager {
            test_store: Some(store.clone()),
            ..Default::default()
        };
        page.accept(Ok(store.snapshot()?));
        click_row(
            &mut page,
            &Context::default(),
            "Enable built-ins",
            Modifiers::NONE,
        );
        assert!(page.error.is_none(), "{:?}", page.error);
        store.snapshot()?.require_active(&key)?;
        Ok(())
    }
    #[tokio::test]
    async fn mods_page_updates_selected_builtins_across_rebuilds() -> Result<()> {
        let root = tempfile::tempdir()?;
        let mut host = fixture_host();
        let selected = host.key("standard");
        let disabled = host.key("alternate");
        let old = Store::new(root.path().into(), host.clone())?;
        assert_eq!(old.snapshot()?.builtin_updates().count(), 0);
        old.change(&[
            Change::Permit(selected.clone()),
            Change::Activate(selected.clone()),
            Change::Permit(disabled.clone()),
        ])?;

        host.digest = cloud_terrastodon_ctmp::digest(b"recompiled");
        let current = host.key("standard");
        let other = host.key("alternate");
        let store = std::sync::Arc::new(Store::new(root.path().into(), host)?);
        let mut page = ModManager {
            test_store: Some(store.clone()),
            ..Default::default()
        };
        let before = store.snapshot()?;
        assert_eq!(before.builtin_updates().count(), 1);
        page.accept(Ok(before));
        click_row(
            &mut page,
            &Context::default(),
            "Update built-ins",
            Modifiers::NONE,
        );
        assert!(page.error.is_none(), "{:?}", page.error);
        let after = store.snapshot()?;
        after.require_active(&current)?;
        assert!(!after.row(&selected)?.selected);
        assert!(after.row(&selected)?.permitted);
        assert!(after.row(&disabled)?.permitted);
        assert!(!after.row(&other)?.permitted);
        assert_eq!(after.builtin_updates().count(), 0);
        Ok(())
    }

    #[tokio::test]
    async fn mods_page_shows_builtin_conflict_report() -> Result<()> {
        use cloud_terrastodon_ctmp::Command;
        use cloud_terrastodon_ctmp::digest;
        use std::path::Path;
        use std::sync::Arc;
        use tracing::Level;

        // Both app hooks are process-global. A fresh test process also ensures
        // that no earlier eyre error has already installed the default handler.
        const CHILD: &str = "CT_MOD_REPORT_TEST";
        if std::env::var_os(CHILD).is_none() {
            let result = std::process::Command::new(std::env::current_exe()?)
                .args([
                    "--exact",
                    "mod_manager::tests::mods_page_shows_builtin_conflict_report",
                    "--nocapture",
                ])
                .env(CHILD, "1")
                .env("RUST_SPANTRACE", "1")
                .env("RUST_LIB_BACKTRACE", "0")
                .env("RUST_LOG", "info")
                .status()?;
            assert!(result.success());
            return Ok(());
        }
        cloud_terrastodon_app::install_error_hook()?;
        cloud_terrastodon_tracing::init_tracing(Level::INFO, None::<Level>, None::<&Path>, None)?;
        let root = tempfile::tempdir()?;
        let mut host = fixture_host();
        let mut family = Command::new("test", &[]);
        family.children.push(Command::new("list", &[]));
        family.children.push(Command::new("run", &[]));
        host.manifest.mods[1].commands = vec![family];
        let old = Store::new(root.path().into(), host.clone())?;
        for name in ["standard", "alternate"] {
            old.change(&[
                Change::Permit(host.key(name)),
                Change::Activate(host.key(name)),
            ])?;
        }

        host.digest = digest(b"rebuilt");
        host.manifest.mods[0].commands = vec![Command::new("test", &[])];
        let store = Arc::new(Store::new(root.path().into(), host)?);
        let mut page = ModManager {
            test_store: Some(store.clone()),
            ..Default::default()
        };
        let before = store.snapshot()?;
        page.accept(Ok(before.clone()));
        let ctx = Context::default();
        tracing::info_span!("synthetic_window").in_scope(|| {
            click_row(&mut page, &ctx, "Update built-ins", Modifiers::NONE);
        });
        assert_eq!(store.snapshot()?.catalogue, before.catalogue);
        let report = page.error.as_ref().expect("rejected update");
        let plain = report.to_string();
        for detail in [
            "Could not update built-ins",
            "command \"test\"",
            "host::standard",
            "host::alternate",
            "test list",
            "test run",
            "Location:",
            "snapshot.rs",
            "SPANTRACE",
            "change_mods",
            "mod_catalogue",
            "synthetic_window",
        ] {
            assert!(plain.contains(detail), "missing {detail} in {plain}");
        }
        assert!(!plain.contains('\x1b'));
        let frame = draw_page(&mut page, &ctx, vec![], Modifiers::NONE);
        assert!(frame.shapes.iter().any(|shape| matches!(&shape.shape,
            Shape::Text(t) if t.galley.text() == plain && t.galley.job.sections.windows(2).any(|s| s[0].format.color != s[1].format.color)
        )));
        let output = click_output(&mut page, &ctx, "Copy error", Modifiers::NONE);
        assert!(
            output.iter().any(|command| {
                matches!(command, OutputCommand::CopyText(text) if text == &plain)
            })
        );
        click_row(&mut page, &ctx, "Dismiss", Modifiers::NONE);
        assert!(page.error.is_none());
        Ok(())
    }

    #[tokio::test]
    async fn mods_page_rejects_conflicts_and_replaces_atomically() -> Result<()> {
        let root = tempfile::tempdir()?;
        let host = fixture_host();
        let key = |name: &str| host.key(name);
        let store = std::sync::Arc::new(Store::new(root.path().into(), host.clone())?);
        let mut page = ModManager {
            test_store: Some(store.clone()),
            ..Default::default()
        };
        page.accept(store.snapshot());
        let ctx = Context::default();
        let click =
            |page: &mut ModManager, label: &str| click_row(page, &ctx, label, Modifiers::NONE);
        let select = |page: &mut ModManager, name: &str| {
            click(page, "Clear selection");
            click_row(page, &ctx, name, Modifiers::CTRL);
            assert_eq!(page.checked.get(&Id::new(key(name))), Some(&true));
        };
        let position = |page: &mut ModManager| {
            let frame = draw_page(page, &ctx, vec![], Modifiers::NONE);
            (
                text_pos(&frame, "alternate").y,
                text_pos(&frame, "standard").y,
            )
        };
        let before = position(&mut page);
        select(&mut page, "standard");
        assert_eq!(position(&mut page), before);
        let frame = draw_page(&mut page, &ctx, vec![], Modifiers::NONE);
        text_pos(&frame, "Yes");
        text_pos(&frame, "No");
        click(&mut page, "▸");
        let expanded = position(&mut page);
        assert_eq!(expanded.0, before.0);
        assert!(expanded.1 > before.1);
        click(&mut page, "▾");
        assert_eq!(position(&mut page), before);
        let (stale, rx) = mpsc::channel();
        page.background = Some(rx);
        click(&mut page, "Permit and activate");
        assert!(stale.send(store.snapshot()).is_err());
        let before = store.snapshot()?;
        before.require_active(&key("standard"))?;
        select(&mut page, "alternate");
        click(&mut page, "Permit and activate");
        assert!(
            page.error
                .as_ref()
                .is_some_and(|e| e.to_string().contains("select")),
            "{:?}",
            page.error
        );
        assert_eq!(store.snapshot()?.catalogue, before.catalogue);
        click(&mut page, "Permit");
        select(&mut page, "standard");
        click(&mut page, "Mark for replacement");
        select(&mut page, "alternate");
        click(&mut page, "Replace and activate");
        let after = store.snapshot()?;
        after.require_active(&key("alternate"))?;
        assert!(!after.row(&key("standard"))?.active);
        click(&mut page, "Revoke");
        assert!(!store.snapshot()?.row(&key("alternate"))?.permitted);
        Ok(())
    }

    #[tokio::test]
    async fn mods_page_opens_the_clicked_build_and_groups_by_presence() -> Result<()> {
        let root = tempfile::tempdir()?;
        let host = fixture_host();
        let store = Store::new(root.path().into(), host.clone())?;
        let mut page = ModManager::default();
        page.accept(store.snapshot());
        let ctx = Context::default();
        click_row(&mut page, &ctx, "alternate", Modifiers::NONE);
        let key = ctx
            .data(|d| d.get_temp::<String>(Id::new("opened-build")))
            .unwrap();
        assert_eq!(key, host.key("alternate"));
        let mut version = ctx.run_ui(RawInput::default(), |ui| page.show_version(ui, &key));
        version.textures_delta.clear();
        text_pos(&version, "CLI commands (1)");
        text_pos(&version, "Operations (0)");
        text_pos(&version, "Things (0)");
        ctx.data_mut(|d| {
            d.insert_temp(
                Id::new("test-route"),
                PortalTabTarget::Page(PortalPage::Mods),
            )
        });
        let mut setup = ctx.run_ui(RawInput::default(), |ui| {
            let grouping = ui.id().with(Id::new("mod-versions")).with("grouping");
            ui.data_mut(|d| d.insert_temp(grouping, Some("present")));
        });
        setup.textures_delta.clear();
        let frame = draw_page(&mut page, &ctx, vec![], Modifiers::NONE);
        text_pos(&frame, "▾ true (2)");
        text_pos(&frame, "+ Add filter");
        Ok(())
    }

    #[tokio::test]
    async fn mods_page_uses_version_keys_for_sorted_shift_ranges() {
        let mut page = ModManager::default();
        let context = Context::default();
        let rows = ["zulu", "alpha", "bravo", "charlie"].map(|name| InventoryRow {
            id: name.into(),
            key: format!("{name}@1"),
            version: "1".into(),
            added_on: jiff::Timestamp::now(),
            provider: "test".into(),
            origin: "test".into(),
            present: true,
            selected: false,
            active: false,
            permitted: false,
            issue: None,
        });
        page.accept(Ok(Snapshot {
            catalogue: Default::default(),
            rows: rows.to_vec(),
        }));
        let mut click = |label: &str, modifiers| click_row(&mut page, &context, label, modifiers);
        click("Mod ↑", Modifiers::NONE);
        click("bravo", Modifiers::CTRL);
        click("zulu", Modifiers::SHIFT);
        for row in &rows {
            assert_eq!(
                page.checked.get(&Id::new(&row.key)) == Some(&true),
                row.id != "alpha",
                "{}",
                row.id
            );
        }
        let owner =
            ModManager::disabled_owner("Found `help`, but the shell mod is disabled. Open Mods")
                .unwrap();
        page.focus(owner.to_owned());
        assert!(page.checked.is_empty());
        assert_eq!(page.focus.as_deref(), Some("shell"));
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn mods_page_groups_by_provider_prunes_stale_and_updates_rebuilt_external() -> Result<()>
    {
        let root = tempfile::tempdir()?;
        let mut host = fixture_host();
        let old_standard = host.key("standard");
        let old_alternate = host.key("alternate");
        let old_store = Store::new(root.path().join("mods"), host.clone())?;
        old_store.change(&[
            Change::Permit(old_standard.clone()),
            Change::Activate(old_standard.clone()),
            Change::Permit(old_alternate.clone()),
        ])?;

        let candidate = root.path().join("example-provider.exe");
        std::fs::copy(std::env::current_exe()?, &candidate)?;
        let mut manifest = fixture_host().manifest;
        manifest.provider = "example".into();
        manifest.version = "1.0.0".into();
        manifest.mods.truncate(1);
        manifest.mods[0].id = "example".into();
        manifest.mods[0].commands = vec![cloud_terrastodon_ctmp::Command::new("example", &[])];
        manifest.embed(&candidate)?;
        let ext_v1 = cloud_terrastodon_mods::Build::inspect(&candidate)?;
        let ext_v1_key = ext_v1.key("example");
        old_store.add(&candidate, true, Some(&ext_v1.digest))?;
        old_store.change(&[
            Change::Permit(ext_v1_key.clone()),
            Change::Activate(ext_v1_key.clone()),
        ])?;

        // Rebuild host and external executable in place.
        host.digest = cloud_terrastodon_ctmp::digest(b"rebuilt-host");
        manifest.version = "2.0.0".into();
        manifest.embed(&candidate)?;
        let ext_v2 = cloud_terrastodon_mods::Build::inspect(&candidate)?;
        let ext_v2_key = ext_v2.key("example");

        let store = std::sync::Arc::new(Store::new(root.path().join("mods"), host)?);
        let mut page = ModManager {
            test_store: Some(store.clone()),
            ..Default::default()
        };
        page.accept(store.snapshot());
        let ctx = Context::default();

        // Grouped by provider by default, shows update banner and Prune stale (1) for unselected old_alternate.
        let frame = draw_page(&mut page, &ctx, vec![], Modifiers::NONE);
        text_pos(&frame, "▾ host (4)");
        text_pos(&frame, "▾ example (1)");
        text_pos(&frame, "Updates need review");
        text_pos(&frame, "Prune stale (1)");
        text_pos(&frame, "Scan rebuilt mods");

        // Clicking Prune stale removes unselected absent builds without discarding selected updates.
        click_row(&mut page, &ctx, "Prune stale (1)", Modifiers::NONE);
        assert!(page.error.is_none(), "{:?}", page.error);
        assert!(store.snapshot()?.row(&old_alternate).is_err());
        assert!(store.snapshot()?.row(&old_standard)?.selected);
        assert!(store.snapshot()?.row(&ext_v1_key)?.selected);

        // Clicking Refresh scans known sources on disk and surfaces the rebuilt external build.
        click_row(&mut page, &ctx, "Refresh", Modifiers::NONE);
        assert!(page.error.is_none(), "{:?}", page.error);
        let frame = draw_page(&mut page, &ctx, vec![], Modifiers::NONE);
        text_pos(&frame, "Permit & update external (1)");

        // Clicking Permit & update external switches atomically to v2, leaving v1 prunable.
        click_row(
            &mut page,
            &ctx,
            "Permit & update external (1)",
            Modifiers::NONE,
        );
        assert!(page.error.is_none(), "{:?}", page.error);
        let after_ext = store.snapshot()?;
        after_ext.require_active(&ext_v2_key)?;
        assert_eq!(after_ext.attention().external_updates, 0);
        assert_eq!(after_ext.attention().missing_selected_external, 0);

        // Home update banner still reflects the remaining built-in update until updated.
        let mut home_frame = ctx.run_ui(RawInput::default(), |ui| {
            let _ = page.home_update_banner(ui);
        });
        home_frame.textures_delta.clear();
        text_pos(&home_frame, "Mod updates available");
        text_pos(&home_frame, "Update mods");
        Ok(())
    }
}
