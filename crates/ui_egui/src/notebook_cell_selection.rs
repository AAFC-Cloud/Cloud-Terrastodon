use crate::notebook_cell::NotebookCell;
use crate::notebook_workspace::NotebookWorkspace;
use crate::response_tooltip::ResponseTooltip;
use cloud_terrastodon_shell::NotebookCellId;
use cloud_terrastodon_shell::NotebookStore;
use cloud_terrastodon_shell::ShellNotebookCell;
use cloud_terrastodon_ui_shell::shell_checkbox::ShellCheckbox;
use eframe::egui::Button;
use eframe::egui::CursorIcon;
use eframe::egui::Event;
use eframe::egui::Id;
use eframe::egui::Key;
use eframe::egui::Modifiers;
use eframe::egui::Rect;
use eframe::egui::Stroke;
use eframe::egui::Ui;
use eframe::egui::vec2;
use eyre::Result;
use std::collections::HashSet;

/// Selection belongs to a pane and follows stable cell identities through reorders.
#[derive(Default, Clone)]
pub(crate) struct NotebookCellSelection {
    pub ids: HashSet<NotebookCellId>,
    anchor: Option<NotebookCellId>,
    gutter_focus: Option<Id>,
    dragging: Option<NotebookCellId>,
}

impl NotebookCellSelection {
    pub fn select(
        &mut self,
        cells: &[NotebookCell],
        index: usize,
        modifiers: Modifiers,
        focus: Id,
    ) {
        let Some(cell) = cells.get(index) else { return };
        self.dragging = None;
        self.gutter_focus = Some(focus);
        let toggle = modifiers.command || modifiers.ctrl;
        if !toggle {
            self.ids.clear();
        }
        if modifiers.shift
            && let Some(anchor) = cells.iter().position(|c| Some(c.cell_uuid) == self.anchor)
        {
            self.ids.extend(
                cells[anchor.min(index)..=anchor.max(index)]
                    .iter()
                    .map(|c| c.cell_uuid),
            );
        } else {
            self.anchor = Some(cell.cell_uuid);
            if !self.ids.insert(cell.cell_uuid) {
                self.ids.remove(&cell.cell_uuid);
            }
        }
    }

    pub fn saving(&self, workspace: &NotebookWorkspace) -> Option<(usize, bool, bool)> {
        let mut count = 0;
        let mut saved = 0;
        for cell in &workspace.cells {
            if !cell.markdown && self.ids.contains(&cell.cell_uuid) {
                count += 1;
                saved += usize::from(cell.save_results);
            }
        }
        (count > 0).then_some((count, saved == count, saved > 0 && saved < count))
    }

    pub fn is_dragging(&self) -> bool {
        self.dragging.is_some()
    }

    pub fn begin_drag(&mut self, cells: &[NotebookCell], index: usize, focus: Id) {
        let Some(cell) = cells.get(index) else { return };
        if !self.ids.contains(&cell.cell_uuid) {
            self.select(cells, index, Modifiers::NONE, focus);
        }
        self.gutter_focus = Some(focus);
        self.dragging = Some(cell.cell_uuid);
    }

    /// Hit test the actual laid-out cells, including tall results and culled rows.
    /// Return the gap only on release inside this notebook pane.
    pub fn drop_target(&mut self, ui: &Ui, cells: &[Rect]) -> Option<usize> {
        let dragged = self.dragging?;
        let (pointer, held, released, escape) = ui.input(|input| {
            (
                input.pointer.interact_pos(),
                input.pointer.primary_down(),
                input.pointer.primary_released(),
                input.key_pressed(Key::Escape),
            )
        });
        if !held || escape || !self.ids.contains(&dragged) {
            self.dragging = None;
            if escape || !released || !self.ids.contains(&dragged) {
                return None;
            }
        }
        let viewport = ui.clip_rect();
        let pointer = pointer.filter(|pos| viewport.contains(*pos))?;
        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        let gap = cells.partition_point(|cell| cell.center().y < pointer.y);
        let first = cells.first()?;
        let y = cells
            .get(gap)
            .map_or(cells.last()?.bottom() + 6.0, |cell| cell.top() - 6.0);
        let stroke = Stroke::new(2.5, ui.visuals().selection.bg_fill);
        ui.painter().hline(first.x_range(), y, stroke);
        ui.painter()
            .circle_filled(eframe::egui::pos2(first.left() + 4.0, y), 4.0, stroke.color);
        if held {
            let delta = (viewport.top() + 36.0 - pointer.y).max(0.0)
                - (pointer.y - viewport.bottom() + 36.0).max(0.0);
            if delta != 0.0 {
                ui.scroll_with_delta(vec2(0.0, delta * 0.5));
                ui.ctx().request_repaint();
            }
        }
        released.then_some(gap)
    }

    /// Use ordinary clipboard events only while the gutter or cell menu owns focus.
    pub fn toolbar(
        &mut self,
        ui: &mut Ui,
        workspace: &mut NotebookWorkspace,
        store: &NotebookStore,
        clipboard: &mut Option<String>,
    ) -> Result<bool> {
        let selected: Vec<_> = workspace
            .cells
            .iter()
            .enumerate()
            .filter(|(_, cell)| self.ids.contains(&cell.cell_uuid))
            .map(|(index, _)| index)
            .collect();
        if selected.len() != self.ids.len() {
            self.ids = selected
                .iter()
                .map(|&i| workspace.cells[i].cell_uuid)
                .collect();
        }
        let any = !selected.is_empty();
        let idle = !workspace.run_all.running() && !self.is_dragging();
        let can_remove = !self.is_dragging()
            && any
            && selected
                .iter()
                .all(|&i| workspace.can_remove_cell(&workspace.cells[i]));
        let mut copy = false;
        let mut cut = false;
        let mut delete = false;
        let mut up = false;
        let mut down = false;
        let mut paste = None;
        let mut clear = false;
        let mut select_all = false;
        if self
            .gutter_focus
            .is_some_and(|id| ui.memory(|memory| memory.has_focus(id)))
        {
            ui.input_mut(|input| {
                input.events.retain(|event| {
                    match event {
                        Event::Copy if any => copy = true,
                        Event::Cut if can_remove => cut = true,
                        Event::Paste(text) if idle => paste = Some(text.clone()),
                        _ => return true,
                    }
                    false
                });
                select_all = input.consume_key(Modifiers::COMMAND, Key::A);
                delete = can_remove && input.consume_key(Modifiers::NONE, Key::Delete);
                up = input.consume_key(Modifiers::ALT, Key::ArrowUp);
                down = input.consume_key(Modifiers::ALT, Key::ArrowDown);
                clear = input.consume_key(Modifiers::NONE, Key::Escape);
            });
        }
        let label = if any {
            format!("{} selected", selected.len())
        } else {
            "Cells".to_owned()
        };
        let selection_label = ui.menu_button(label, |ui| {
            ui.weak("Click the gutter to select or drag cells");
            ui.weak("Ctrl-click to toggle · Shift-click for a range");
            ui.separator();
            select_all |= ui.add(Button::new("Select all").shortcut_text("Ctrl+A")).clicked();
            if let Some((count, mut enabled, mixed)) = self.saving(workspace)
                && ui.add(ShellCheckbox::new(&mut enabled,
                    format!("Save execution results ({count} selected)"))
                    .indeterminate(mixed)).changed()
            {
                workspace.save_cells(store, &self.ids, enabled);
                ui.close();
            }
            copy |= ui.add_enabled(any, Button::new("Copy cells").shortcut_text("Ctrl+C")).clicked();
            cut |= ui.add_enabled(can_remove, Button::new("Cut cells").shortcut_text("Ctrl+X")).clicked();
            if ui.add_enabled(idle && clipboard.is_some(), Button::new("Paste cells").shortcut_text("Ctrl+V"))
                .tooltip_above("Insert copies after the selection, or append. Ctrl+V uses the system clipboard.")
                .clicked() {
                paste = clipboard.clone();
            }
            ui.separator();
            up |= ui.add_enabled(idle && any, Button::new("Move up").shortcut_text("Alt+Up")).clicked();
            down |= ui.add_enabled(idle && any, Button::new("Move down").shortcut_text("Alt+Down")).clicked();
            delete |= ui.add_enabled(can_remove, Button::new("Delete cells").shortcut_text("Delete")).clicked();
            clear |= ui.add_enabled(any, Button::new("Deselect").shortcut_text("Esc")).clicked();
            if select_all || copy || cut || delete || paste.is_some() || up || down || clear {
                ui.close();
            }
        }).response;
        if select_all {
            self.ids = workspace.cells.iter().map(|c| c.cell_uuid).collect();
        } else if clear {
            *self = Self::default();
        } else if copy || cut || delete {
            if copy || cut {
                let cells = selected
                    .iter()
                    .map(|&i| {
                        let cell = &workspace.cells[i];
                        if cell.markdown {
                            ShellNotebookCell::Markdown(cell.source.clone())
                        } else {
                            ShellNotebookCell::Code(cell.source.clone())
                        }
                    })
                    .collect::<Vec<_>>();
                let text = facet_json::to_string(&cells)?;
                ui.ctx().copy_text(text.clone());
                *clipboard = Some(text);
            }
            if (cut || delete) && can_remove {
                for &index in selected.iter().rev() {
                    workspace.remove_cell_persisted(store, index);
                }
                // Keep keyboard paste available after the focused cell is gone.
                selection_label.request_focus();
                *self = Self {
                    gutter_focus: Some(selection_label.id),
                    ..Self::default()
                };
                return Ok(true);
            }
        } else if let Some(text) = paste {
            let cells: Vec<ShellNotebookCell> = facet_json::from_str(&text)?;
            if cells.is_empty() {
                return Ok(false);
            }
            let start = selected
                .last()
                .map_or(workspace.cells.len(), |last| last + 1);
            let end = start + cells.len();
            workspace.insert_sources(store, start, cells);
            self.ids = workspace.cells[start..end]
                .iter()
                .map(|cell| cell.cell_uuid)
                .collect();
            self.anchor = Some(workspace.cells[start].cell_uuid);
            selection_label.request_focus();
            self.gutter_focus = Some(selection_label.id);
            return Ok(true);
        } else if idle && any && (up || down) {
            return Ok(workspace.move_cells(store, &self.ids, down));
        }
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_execution::ExecutionOrigin;
    use cloud_terrastodon_shell::NotebookCellDisclosure;
    use eframe::egui::Context;
    use eframe::egui::RawInput;
    use std::time::Duration;

    #[test]
    fn notebook_selection_drops_only_at_a_gap_inside_the_pane() {
        use crate::notebook_cell::NotebookCellTrust;
        use eframe::egui::PointerButton;
        use eframe::egui::pos2;

        let ctx = Context::default();
        let cells = [NotebookCell::new(
            1,
            false,
            "echo hi".to_owned(),
            NotebookCellTrust::Trusted,
        )];
        let mut selection = NotebookCellSelection::default();
        let rects = [
            Rect::from_min_size(pos2(10.0, 35.0), vec2(470.0, 80.0)),
            Rect::from_min_size(pos2(10.0, 145.0), vec2(470.0, 300.0)),
        ];
        let drop_at = |selection: &mut NotebookCellSelection, y| {
            selection.begin_drag(&cells, 0, Id::new("gutter"));
            let mut gap = None;
            for pressed in [true, false] {
                let pos = pos2(20.0, if pressed { 50.0 } else { y });
                let mut output = ctx.run_ui(
                    RawInput {
                        screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(500.0, 500.0))),
                        events: vec![
                            Event::PointerMoved(pos),
                            Event::PointerButton {
                                pos,
                                button: PointerButton::Primary,
                                pressed,
                                modifiers: Modifiers::NONE,
                            },
                        ],
                        ..Default::default()
                    },
                    |ui| {
                        gap = selection.drop_target(ui, &rects);
                    },
                );
                output.textures_delta.clear();
                if pressed {
                    assert!(gap.is_none());
                }
            }
            assert!(selection.dragging.is_none());
            gap
        };
        assert_eq!(drop_at(&mut selection, 30.0), Some(0));
        assert_eq!(drop_at(&mut selection, 255.0), Some(1));
        assert_eq!(drop_at(&mut selection, 385.0), Some(2));
        assert_eq!(drop_at(&mut selection, 525.0), None);
    }

    #[tokio::test]
    async fn notebook_selection_moves_cuts_and_pastes_in_document_order() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = NotebookStore::new(dir.path().into());
        let ctx = Context::default();
        let mut book = NotebookWorkspace::from_snapshot(
            &ctx,
            store.create("Selection", ExecutionOrigin::User)?,
        );
        book.insert_sources(
            &store,
            0,
            vec![
                ShellNotebookCell::Code("echo a".into()),
                ShellNotebookCell::Markdown("b".into()),
                ShellNotebookCell::Code("echo c".into()),
                ShellNotebookCell::Code("echo d".into()),
            ],
        );
        let ids = |workspace: &NotebookWorkspace| {
            workspace
                .cells
                .iter()
                .map(|c| c.cell_uuid)
                .collect::<Vec<_>>()
        };
        let original = ids(&book);
        let mut selection = NotebookCellSelection::default();
        let header = Id::new("selected-cell");
        selection.select(&book.cells, 1, Modifiers::NONE, header);
        selection.select(&book.cells, 3, Modifiers::SHIFT, header);
        assert_eq!(selection.ids.len(), 3);
        selection.select(&book.cells, 2, Modifiers::CTRL, header);
        assert!(book.move_cells(&store, &selection.ids, false));
        assert_eq!(
            ids(&book),
            [original[1], original[0], original[3], original[2]]
        );
        assert!(book.move_cells(&store, &selection.ids, true));
        assert_eq!(ids(&book), original);

        // Moving a discontiguous selection gathers it at the original gap.
        selection.begin_drag(&book.cells, 3, header);
        assert!(book.move_cells_to(&store, &selection.ids, 0));
        assert_eq!(
            ids(&book),
            [original[1], original[3], original[0], original[2]]
        );
        assert!(!book.move_cells_to(&store, &selection.ids, 1));
        assert!(book.move_cells_to(&store, &selection.ids, 4));
        assert_eq!(
            ids(&book),
            [original[0], original[2], original[1], original[3]]
        );
        assert!(book.move_cells_to(&store, &selection.ids, 1));
        assert_eq!(
            ids(&book),
            [original[0], original[1], original[3], original[2]]
        );
        selection.begin_drag(&book.cells, 3, header);
        assert_eq!(selection.ids.len(), 1);
        assert!(book.move_cells_to(&store, &selection.ids, 2));
        assert_eq!(ids(&book), original);
        selection.select(&book.cells, 1, Modifiers::NONE, header);
        selection.select(&book.cells, 3, Modifiers::CTRL, header);

        let mut clipboard = None;
        let mut frame = |event, book: &mut NotebookWorkspace| {
            let mut changed = false;
            let mut frame = ctx.run_ui(
                RawInput {
                    events: vec![event],
                    ..Default::default()
                },
                |ui| {
                    if selection.gutter_focus == Some(header) {
                        ui.memory_mut(|m| m.request_focus(header));
                    }
                    changed |= selection.toolbar(ui, book, &store, &mut clipboard).unwrap();
                },
            );
            frame.textures_delta.clear();
            (changed, clipboard.clone())
        };
        let (changed, copied) = frame(Event::Copy, &mut book);
        assert!(!changed);
        assert_eq!(ids(&book), original);
        let (changed, cut) = frame(Event::Cut, &mut book);
        assert!(changed);
        assert_eq!(copied, cut);
        assert_eq!(ids(&book), [original[0], original[2]]);
        assert!(frame(Event::Paste(cut.unwrap()), &mut book).0);
        assert_eq!(book.cells[2].source, "b");
        assert!(book.cells[2].markdown);
        assert_eq!(book.cells[3].source, "echo d");
        assert!(book.cells[3].needs_review());
        assert_eq!(book.cells[3].disclosure, NotebookCellDisclosure::Private);
        assert!(
            book.cells[2..]
                .iter()
                .all(|c| !original.contains(&c.cell_uuid))
        );
        let (changed, preserved) = frame(
            Event::Key {
                key: Key::Delete,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            },
            &mut book,
        );
        assert!(changed);
        assert_eq!(preserved, copied);
        assert_eq!(ids(&book), [original[0], original[2]]);
        let expected = ids(&book);
        tokio::time::timeout(Duration::from_secs(10), async {
            while !book.writes.is_empty() {
                book.poll_writes();
                tokio::task::yield_now().await;
            }
        })
        .await?;
        assert!(book.last_error.is_none());
        assert_eq!(ids(&book), expected);
        assert_eq!(
            store
                .snapshot(book.id, None)?
                .cells
                .iter()
                .map(|c| c.id)
                .collect::<Vec<_>>(),
            expected
        );
        Ok(())
    }

    #[tokio::test]
    async fn notebook_selection_can_delete_queued_cells_while_batch_runs_but_not_active_cell()
    -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = NotebookStore::new(dir.path().into());
        let ctx = Context::default();
        let mut book = NotebookWorkspace::from_snapshot(
            &ctx,
            store.create("Selection during run", ExecutionOrigin::User)?,
        );
        book.insert_sources(
            &store,
            0,
            vec![
                ShellNotebookCell::Code("echo running".into()),
                ShellNotebookCell::Code("variable set --help".into()),
                ShellNotebookCell::Code("echo later".into()),
            ],
        );
        let running_id = book.cells[0].cell_uuid;
        let queued_id = book.cells[1].cell_uuid;
        let later_id = book.cells[2].cell_uuid;

        book.run_all.start_run_all(&book.cells);
        assert_eq!(book.run_all.poll(&mut book.cells), Some(0));
        let _cancel = book.cells[0].begin_test_run();
        book.run_all.track(running_id, 1);

        let mut selection = NotebookCellSelection::default();
        let header = Id::new("selected-during-run");
        let mut clipboard = None;
        let delete_key = || Event::Key {
            key: Key::Delete,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        let mut press_delete = |selection: &mut NotebookCellSelection,
                                book: &mut NotebookWorkspace| {
            let mut changed = false;
            let mut frame = ctx.run_ui(
                RawInput {
                    events: vec![delete_key()],
                    ..Default::default()
                },
                |ui| {
                    if selection.gutter_focus == Some(header) {
                        ui.memory_mut(|m| m.request_focus(header));
                    }
                    changed |= selection.toolbar(ui, book, &store, &mut clipboard).unwrap();
                },
            );
            frame.textures_delta.clear();
            changed
        };

        // Selecting the actively running cell blocks deletion.
        selection.select(&book.cells, 0, Modifiers::NONE, header);
        assert!(!press_delete(&mut selection, &mut book));
        assert_eq!(book.cells.len(), 3);

        // Selecting the queued cell allows deletion while the run stays healthy.
        selection.select(&book.cells, 1, Modifiers::NONE, header);
        assert!(press_delete(&mut selection, &mut book));
        assert_eq!(
            book.cells.iter().map(|c| c.cell_uuid).collect::<Vec<_>>(),
            [running_id, later_id]
        );
        assert!(book.run_all.running());
        assert!(book.run_all.run().unwrap().cell(queued_id).is_none());
        Ok(())
    }
}
