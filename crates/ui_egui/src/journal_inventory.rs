use crate::background_load::launch;
use crate::background_load::receive;
use crate::capture_gui_failure::capture_gui_failure;
use crate::portal_tab_open::PortalTabOpen;
use crate::reflected_table::ReflectedTable;
use eframe::egui::Button;
use eframe::egui::Id;
use eframe::egui::Modal;
use eframe::egui::ScrollArea;
use eframe::egui::Ui;
use eyre::Result;
use eyre::WrapErr;
use facet::Facet;
use std::collections::HashMap;
use std::collections::HashSet;
use std::fmt::Debug;
use std::fmt::Display;
use std::hash::Hash;
use std::sync::mpsc::Receiver;
use teamy_tracing::DiagnosticReport;
use teamy_tracing::gui::DiagnosticReportView;

type Deletion<I> = Receiver<Result<Vec<(I, Result<()>)>>>;

/// Coordinates permanent journal deletion across panes. A confirmation freezes
/// both identity and revision, even if a refresh changes the row order or title.
pub(crate) struct JournalInventory<I> {
    pending: HashSet<I>,
    deletion: Option<Deletion<I>>,
    failures: Vec<DiagnosticReport>,
    pub generation: u64,
}

impl<I> Default for JournalInventory<I> {
    fn default() -> Self {
        Self {
            pending: HashSet::new(),
            deletion: None,
            failures: Vec::new(),
            generation: 0,
        }
    }
}

impl<I: Copy + Debug + Display + Eq + Hash + Send + Sync + 'static> JournalInventory<I> {
    pub fn deleting(&self, id: I) -> bool {
        self.pending.contains(&id)
    }

    /// The window polls even when the initiating tab is no longer visible.
    /// Invalidate only successful deletions and report failures individually.
    pub fn poll(&mut self) -> Option<Vec<I>> {
        let result = receive(&mut self.deletion)?;
        self.pending.clear();
        self.generation = self.generation.wrapping_add(1);
        let mut deleted = Vec::new();
        match result {
            Ok(results) => {
                for (id, result) in results {
                    match result {
                        Ok(()) => deleted.push(id),
                        Err(error) => self
                            .failures
                            .push(capture_gui_failure(error, "Deletion failed")),
                    }
                }
            }
            Err(error) => self
                .failures
                .push(capture_gui_failure(error, "Deletion interrupted")),
        }
        Some(deleted)
    }

    // Each inventory owns its table, row projection, activity check and typed store operation.
    #[allow(clippy::too_many_arguments)]
    pub fn show<T: Facet<'static>, R: Copy + Display + Send + Sync + 'static>(
        &mut self,
        ui: &mut Ui,
        kind: &'static str,
        table: ReflectedTable<'_>,
        rows: &[T],
        entry: impl Fn(&T) -> (I, R, &str),
        busy: impl Fn(I) -> bool,
        delete: impl Fn(I, R) -> Result<()> + Send + 'static,
    ) -> Option<PortalTabOpen> {
        let key = ui.make_persistent_id(("journal-selection", kind));
        let review_key = key.with("review");
        let mut checked = ui
            .data_mut(|d| d.remove_temp::<HashMap<Id, bool>>(key))
            .unwrap_or_default();
        let mut review = ui.data_mut(|d| d.remove_temp::<Vec<(I, R, String)>>(review_key));
        let selected = rows
            .iter()
            .map(&entry)
            .filter(|(id, _, _)| checked.get(&Id::new(*id)) == Some(&true))
            .collect::<Vec<_>>();
        if checked.len() != selected.len() {
            checked = selected
                .iter()
                .map(|(id, _, _)| (Id::new(*id), true))
                .collect();
        }
        ui.horizontal(|ui| {
            if ui
                .add_enabled(
                    self.deletion.is_none() && !selected.is_empty(),
                    Button::new(format!("Delete selected ({})", selected.len())),
                )
                .clicked()
            {
                review = Some(
                    selected
                        .iter()
                        .map(|&(id, revision, title)| (id, revision, title.to_owned()))
                        .collect(),
                );
            }
            if self.deletion.is_some() {
                ui.spinner();
                ui.weak("Deleting…");
            }
            if !self.failures.is_empty() && ui.button("Dismiss errors").clicked() {
                self.failures.clear();
            }
        });
        for report in &self.failures {
            DiagnosticReportView::new(report).show(ui);
        }
        if let Some(items) = review {
            let mut confirm = false;
            let mut cancel = false;
            let modal = Modal::new(review_key).show(ui.ctx(), |ui| {
                ui.set_max_width(520.0);
                let plural = if items.len() == 1 { "" } else { "s" };
                ui.heading(format!("Permanently delete {} {kind}{plural}?", items.len()));
                ui.label("This removes the selected items and their entire revision history. This cannot be undone.");
                ui.add_space(6.0);
                let mut blocked = false;
                ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                    for (id, revision, title) in &items {
                        ui.strong(title);
                        ui.monospace(format!("{id} · r{revision}"));
                        if busy(*id) {
                            blocked = true;
                            ui.colored_label(ui.visuals().warn_fg_color, "Finish active work and edits first.");
                        }
                    }
                });
                ui.separator();
                ui.horizontal(|ui| {
                    cancel = ui.button("Cancel").clicked();
                    confirm = ui.add_enabled(!blocked && self.deletion.is_none(), Button::new("Delete permanently")).clicked();
                });
            });
            if confirm {
                self.pending.extend(items.iter().map(|item| item.0));
                self.failures.clear();
                self.deletion = Some(launch(ui, move || {
                    Ok(items
                        .into_iter()
                        .map(|(id, revision, _)| {
                            (
                                id,
                                delete(id, revision).wrap_err_with(|| {
                                    format!("Deleting {kind} {id} at revision {revision}")
                                }),
                            )
                        })
                        .collect())
                }));
            } else if !cancel && !modal.should_close() {
                ui.data_mut(|d| d.insert_temp(review_key, items));
            }
        }
        let open = table
            .initially_sorted_by("updated_at")
            .initially_descending()
            .with_result_count()
            .show_explorable(ui, rows, |row| Id::new(entry(row).0), &mut checked);
        ui.data_mut(|d| d.insert_temp(key, checked));
        open
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reflected_table_column::ReflectedTableColumn;
    use cloud_terrastodon_execution::ExecutionOrigin;
    use cloud_terrastodon_shell::NotebookEventKind;
    use cloud_terrastodon_shell::NotebookStore;
    use eframe::egui::Context;
    use eframe::egui::Event;
    use eframe::egui::Modifiers;
    use eframe::egui::PointerButton;
    use eframe::egui::Pos2;
    use eframe::egui::RawInput;
    use eframe::egui::Rect;
    use eframe::egui::Shape;
    use eframe::egui::Vec2;
    use std::time::Duration;

    #[tokio::test]
    async fn reviewed_selection_survives_reordering_and_keeps_newer_revisions() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = NotebookStore::new(dir.path().into());
        let actor = ExecutionOrigin::User;
        let first = store.create("Same title", actor)?;
        let other = store.create("Same title", actor)?;
        let changed = store.create("Edited", actor)?;
        let ctx = Context::default();
        let mut inventory = JournalInventory::default();
        let columns = [
            ReflectedTableColumn::new("Title", "title"),
            ReflectedTableColumn::new("Last activity", "updated_at"),
        ];
        let mut frame = |events, preselect: bool| {
            let rows = store.list().unwrap();
            let mut output = ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 680.0))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    if preselect {
                        let key = ui.make_persistent_id(("journal-selection", "notebook"));
                        ui.data_mut(|d| {
                            d.insert_temp(
                                key,
                                HashMap::from([
                                    (Id::new(first.id), true),
                                    (Id::new(changed.id), true),
                                ]),
                            )
                        });
                    }
                    let store = store.clone();
                    inventory.show(
                        ui,
                        "notebook",
                        ReflectedTable::new("test", &columns),
                        &rows,
                        |row| (row.id, row.revision, &row.title),
                        |_| false,
                        move |id, rev| store.delete(id, rev),
                    );
                },
            );
            output.textures_delta.clear();
            output
        };
        frame(vec![], true);
        let mut click = |label: &str| {
            frame(vec![], false);
            let output = frame(vec![], false);
            let pos = output
                .shapes
                .iter()
                .find_map(|clipped| match &clipped.shape {
                    Shape::Text(s) if s.galley.text() == label => {
                        Some(s.visual_bounding_rect().center())
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("Missing {label}"));
            for pressed in [true, false] {
                frame(
                    vec![
                        Event::PointerMoved(pos),
                        Event::PointerButton {
                            pos,
                            button: PointerButton::Primary,
                            pressed,
                            modifiers: Modifiers::NONE,
                        },
                    ],
                    false,
                );
            }
        };
        click("Delete selected (2)");
        click("Cancel");
        assert_eq!(store.list()?.len(), 3);
        click("Delete selected (2)");
        store.append_event(
            changed.id,
            actor,
            NotebookEventKind::Renamed {
                title: "Edited again".into(),
            },
        )?;
        click("Delete permanently");
        let deleted = tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                if let Some(result) = inventory.poll() {
                    break result;
                }
                tokio::task::yield_now().await;
            }
        })
        .await?;
        assert_eq!(deleted, [first.id]);
        assert_eq!(inventory.failures.len(), 1);
        assert_eq!(store.snapshot(changed.id, None)?.title, "Edited again");
        assert_eq!(store.snapshot(other.id, None)?.title, "Same title");
        Ok(())
    }
}
