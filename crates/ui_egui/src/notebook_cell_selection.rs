use crate::notebook_cell::NotebookCell;
use crate::notebook_workspace::NotebookWorkspace;
use cloud_terrastodon_shell::NotebookCellId;
use cloud_terrastodon_shell::NotebookStore;
use cloud_terrastodon_shell::ShellNotebookCell;
use eframe::egui::Button;
use eframe::egui::Event;
use eframe::egui::Id;
use eframe::egui::Key;
use eframe::egui::Modifiers;
use eframe::egui::Ui;
use eyre::Result;
use std::collections::HashSet;

/// Selection belongs to a pane and follows stable cell identities through reorders.
#[derive(Default, Clone)]
pub(crate) struct NotebookCellSelection {
    pub ids: HashSet<NotebookCellId>,
    anchor: Option<NotebookCellId>,
    header_focus: Option<Id>,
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
        self.header_focus = Some(focus);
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

    /// Use ordinary clipboard events only while a cell header owns focus.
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
        let idle = !workspace.run_all.running();
        let can_cut = idle
            && any
            && selected.iter().all(|&i| {
                let cell = &workspace.cells[i];
                !cell.has_task() && !cell.needs_response()
            });
        let mut copy = false;
        let mut cut = false;
        let mut up = false;
        let mut down = false;
        let mut paste = None;
        let mut clear = false;
        if self
            .header_focus
            .is_some_and(|id| ui.memory(|memory| memory.has_focus(id)))
        {
            ui.input_mut(|input| {
                input.events.retain(|event| {
                    match event {
                        Event::Copy if any => copy = true,
                        Event::Cut if can_cut => cut = true,
                        Event::Paste(text) if idle => paste = Some(text.clone()),
                        _ => return true,
                    }
                    false
                });
                up = input.consume_key(Modifiers::ALT, Key::ArrowUp);
                down = input.consume_key(Modifiers::ALT, Key::ArrowDown);
                clear = input.consume_key(Modifiers::NONE, Key::Escape);
            });
        }
        let selection_label = ui
            .horizontal_wrapped(|ui| {
                let label = ui
                    .weak(if any {
                        format!("{} selected", selected.len())
                    } else {
                        "Select cells by number".into()
                    })
                    .on_hover_text("Ctrl-click toggles cells. Shift-click selects a range.");
                copy |= ui
                    .add_enabled(any, Button::new("Copy cells"))
                    .on_hover_text("Ctrl+C · Copy source only")
                    .clicked();
                cut |= ui
                    .add_enabled(can_cut, Button::new("Cut cells"))
                    .on_hover_text("Ctrl+X · Copy source and remove selected cells")
                    .clicked();
                if ui
                    .add_enabled(idle && clipboard.is_some(), Button::new("Paste cells"))
                    .on_hover_text("Insert copies after the selection, or append. Ctrl+V uses the system clipboard.")
                    .clicked()
                {
                    paste = clipboard.clone();
                }
                up |= ui
                    .add_enabled(idle && any, Button::new("↑ Move up"))
                    .on_hover_text("Alt+Up")
                    .clicked();
                down |= ui
                    .add_enabled(idle && any, Button::new("↓ Move down"))
                    .on_hover_text("Alt+Down")
                    .clicked();
                clear |= ui
                    .add_enabled(any, Button::new("Deselect"))
                    .on_hover_text("Escape")
                    .clicked();
                label
            })
            .inner;
        if clear {
            *self = Self::default();
        } else if copy || cut {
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
            if cut && can_cut {
                for &index in selected.iter().rev() {
                    workspace.remove_cell_persisted(store, index);
                }
                // Keep keyboard paste available after the focused cell is gone.
                selection_label.request_focus();
                *self = Self {
                    header_focus: Some(selection_label.id),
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
            self.header_focus = Some(selection_label.id);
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

        let mut clipboard = None;
        let mut frame = |event, book: &mut NotebookWorkspace| {
            let mut changed = false;
            let mut frame = ctx.run_ui(
                RawInput {
                    events: vec![event],
                    ..Default::default()
                },
                |ui| {
                    if selection.header_focus == Some(header) {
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
}
