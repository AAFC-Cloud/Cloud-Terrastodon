use crate::reflected_table::ReflectedTable;
use crate::reflected_table_column::ReflectedTableColumn;
use cloud_terrastodon_mods::Change;
use cloud_terrastodon_mods::Snapshot;
use cloud_terrastodon_mods::Store;
use cloud_terrastodon_shell::mod_store;
use eframe::egui::Button;
use eframe::egui::Id;
use eframe::egui::ScrollArea;
use eframe::egui::Ui;
use eyre::Result;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Duration;
use std::time::Instant;

/// UI selections are keyed by the full mod and build identity. Sorting and
/// external upgrades can never transfer a checkmark to a different build.
#[derive(Default)]
pub(crate) struct ModManager {
    snapshot: Option<Snapshot>,
    checked: HashMap<Id, bool>,
    focus: Option<String>,
    path: String,
    in_place: bool,
    error: Option<String>,
    pending: Option<mpsc::Receiver<Result<Snapshot>>>,
    refreshed: Option<Instant>,
    replace: Option<String>,
}

impl ModManager {
    pub fn disabled_owner(message: &str) -> Option<&str> {
        let prefix = message.split_once(" mod is ")?.0;
        let owner = prefix.rsplit_once(", but the ")?.1;
        (!owner.is_empty() && !owner.contains(char::is_whitespace)).then_some(owner)
    }

    pub fn focus(&mut self, owner: String) {
        self.focus = Some(owner);
        self.checked.clear();
        self.refreshed = None;
    }

    fn submit(&mut self, ui: &Ui, task: impl FnOnce(&Store) -> Result<Snapshot> + Send + 'static) {
        if self.pending.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        let ctx = ui.ctx().clone();
        // Inspecting a CUDA bundle may read gigabytes. Keep it off the frame thread.
        std::thread::spawn(move || {
            let _ = tx.send(mod_store().and_then(task));
            ctx.request_repaint();
        });
    }

    fn accept(&mut self, result: Result<Snapshot>) {
        self.pending = None;
        self.refreshed = Some(Instant::now());
        match result {
            Ok(snapshot) => {
                self.checked
                    .retain(|id, _| snapshot.rows.iter().any(|row| Id::new(&row.key) == *id));
                self.snapshot = Some(snapshot);
            }
            Err(error) => self.error = Some(format!("{error:#}")),
        }
    }

    pub fn show(&mut self, ui: &mut Ui) {
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok(result) => self.accept(result),
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.accept(Err(eyre::eyre!("Mod inspection stopped")))
                }
                Err(mpsc::TryRecvError::Empty) => (),
            }
        }
        ui.heading("Mods");
        ui.label("Adding a build records its commands. Permit the exact build and activate it to use those commands in the shell.");
        let busy = self.pending.is_some();
        let mut refresh = false;
        let mut discover = false;
        let mut add = false;
        ui.add_enabled_ui(!busy, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label("Provider executable");
                ui.text_edit_singleline(&mut self.path);
                ui.checkbox(&mut self.in_place, "Track in place").on_hover_text("By default CT copies the executable and declared dependencies to a versioned directory.");
                add = ui.add_enabled(!self.path.trim().is_empty(),Button::new("Add")).clicked();
                refresh = ui.button("Refresh").clicked();
                discover = ui.button("Check for updates").on_hover_text("Inspect known sources and matching names on PATH").clicked();
            });
        });
        if busy {
            ui.spinner();
        }
        if let Some(error) = &self.error {
            ui.colored_label(ui.visuals().error_fg_color, error);
            if ui.button("Dismiss").clicked() {
                self.error = None;
            }
        }
        let mut edits = Vec::new();
        if let Some(snapshot) = &self.snapshot {
            if let Some(owner) = &self.focus {
                ui.horizontal(|ui| {
                    ui.label(format!("Showing versions of {owner}"));
                    if ui.button("Show all").clicked() {
                        refresh = true;
                    }
                });
                if refresh {
                    self.focus = None;
                }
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
            ui.horizontal_wrapped(|ui| {
                ui.label(format!("{} selected", selected.len()));
                ui.add_enabled_ui(!busy && !selected.is_empty(), |ui| {
                    for (label, change) in [
                        ("Permit", Change::Permit as fn(String) -> Change),
                        ("Activate", Change::Activate),
                        ("Deactivate", Change::Deactivate),
                        ("Revoke", Change::Revoke),
                        ("Remove", Change::Remove),
                    ] {
                        if ui.button(label).clicked() {
                            edits.extend(selected.iter().map(|r| change(r.key.clone())));
                        }
                    }
                    if ui.button("Permit and activate").clicked() {
                        for row in &selected {
                            edits.push(Change::Permit(row.key.clone()));
                            edits.push(Change::Activate(row.key.clone()));
                        }
                    }
                    if let [row] = selected.as_slice() {
                        if row.selected && ui.button("Mark for replacement").clicked() {
                            self.replace = Some(row.key.clone());
                        }
                        if let Some(old) = &self.replace
                            && old != &row.key
                            && ui
                                .button("Replace and activate")
                                .on_hover_text(format!("Deactivate {old} and activate {}", row.key))
                                .clicked()
                        {
                            edits.extend([
                                Change::Deactivate(old.clone()),
                                Change::Activate(row.key.clone()),
                            ]);
                            self.replace = None;
                        }
                    }
                });
                if ui.button("Clear selection").clicked() {
                    self.checked.clear();
                }
            });
            if let Some(old) = &self.replace {
                ui.label(format!("Replacing {old}. Select a permitted replacement."));
                if ui.button("Cancel replacement").clicked() {
                    self.replace = None;
                }
            }
            if let [row] = selected.as_slice() {
                ui.collapsing(format!("Inspect {}", row.key), |ui| {
                    if let Ok((build, descriptor)) = snapshot.catalogue.resolve(&row.key) {
                        ScrollArea::both().max_height(220.0).show(ui, |ui| {
                            ui.monospace(format!(
                                "{descriptor:#?}\nDependencies\n{:#?}",
                                build.manifest.dependencies
                            ));
                        });
                    }
                });
            }
            let columns = [
                ReflectedTableColumn::new("Mod", "id")
                    .with_row_link()
                    .with_width(170.0)
                    .groupable(),
                ReflectedTableColumn::new("Version", "version"),
                ReflectedTableColumn::new("Present", "present"),
                ReflectedTableColumn::new("Permitted", "permitted"),
                ReflectedTableColumn::new("Selected", "selected"),
                ReflectedTableColumn::new("Active", "active"),
                ReflectedTableColumn::new("Issue", "issue").with_width(220.0),
                ReflectedTableColumn::new("Provider", "provider").groupable(),
                ReflectedTableColumn::new("Origin", "origin").with_width(240.0),
                ReflectedTableColumn::new("Build", "key").with_width(280.0),
            ];
            let mut activated = None;
            ReflectedTable::new("mod-versions", &columns)
                .with_result_count()
                .with_search_hint("Search builds")
                .show_explorable_with_activation(ui, visible, |r| Id::new(&r.key), &mut self.checked, |r| activated = Some(Id::new(&r.key)));
            if let Some(id) = activated {
                self.checked.clear();
                self.checked.insert(id,true);
            }
        }
        if add || discover || refresh || !edits.is_empty() {
            self.error = None;
        }
        if add {
            let path = PathBuf::from(self.path.trim().trim_matches('"'));
            let in_place = self.in_place;
            self.submit(ui, move |store| store.add(&path, in_place, None));
        } else if discover {
            self.submit(ui, Store::discover);
        } else if !edits.is_empty() {
            self.submit(ui, move |store| store.change(&edits));
        } else if refresh
            || self
                .refreshed
                .is_none_or(|t| t.elapsed() >= Duration::from_secs(3))
        {
            self.submit(ui, Store::snapshot);
        }
        ui.ctx().request_repaint_after(Duration::from_secs(3));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_mods::InventoryRow;
    use eframe::egui::{Context,Event,Modifiers,PointerButton,Pos2,RawInput,Rect,Shape,Vec2};

    #[test]
    fn mods_page_uses_version_keys_for_sorted_shift_ranges() {
        let mut page = ModManager::default();
        let context = Context::default();
        let rows = ["zulu","alpha","bravo","charlie"].map(|name| InventoryRow {
            id:name.into(), key:format!("{name}@1"),version:"1".into(),provider:"test".into(),
            origin:"test".into(), present:true, selected:false,active:false,permitted:false,issue:None
        });
        page.accept(Ok(Snapshot{catalogue:Default::default(),rows:rows.to_vec()}));
        let mut draw = |events,modifiers| {
            page.refreshed=Some(Instant::now());
            context.run_ui(RawInput{events,modifiers,screen_rect:Some(Rect::from_min_size(Pos2::ZERO,Vec2::new(1660.,800.))),..Default::default()},|ui|page.show(ui))
        };
        let mut click = |label:&str,modifiers:Modifiers| {
            draw(vec![],modifiers);
            let frame=draw(vec![],modifiers);
            let pos=frame.shapes.iter().find_map(|clipped| match &clipped.shape {
                Shape::Text(text) if text.galley.text()==label => Some(text.visual_bounding_rect().center()),
                _=>None,
            }).unwrap_or_else(||panic!("missing {label}"));
            for pressed in [true,false] {
                draw(vec![Event::PointerMoved(pos),Event::PointerButton{pos,button:PointerButton::Primary,pressed,modifiers}],modifiers);
            }
        };
        click("Mod",Modifiers::NONE);
        click("bravo",Modifiers::CTRL);
        click("zulu",Modifiers::SHIFT);
        for row in &rows {
            assert_eq!(page.checked.get(&Id::new(&row.key))==Some(&true),row.id!="alpha","{}",row.id);
        }
        let owner = ModManager::disabled_owner("Found `help`, but the shell mod is disabled. Open Mods").unwrap();
        page.focus(owner.to_owned());
        assert!(page.checked.is_empty());
        assert_eq!(page.focus.as_deref(),Some("shell"));
    }
}
