use crate::diagnostic_page::show_diagnostic;
use crate::notebook_cell::RenderedCellText;
use crate::portal_tab_open::PortalTabOpen;
use crate::reflected_table::ReflectedTable;
use crate::reflected_table_column::ReflectedTableColumn;
use crate::reflected_table_row_details::ReflectedTableRowDetails;
use crate::reflected_value::ReflectedValue;
use crate::shell_command_catalogue::ShellCommandCatalogue;
use crate::shell_command_row::ShellCommandRow;
use cloud_terrastodon_mods::Snapshot;
use cloud_terrastodon_shell::HelpCommand;
use eframe::egui::Id;
use eframe::egui::ScrollArea;
use eframe::egui::Ui;
use std::collections::HashMap;
use std::sync::Arc;
use teamy_cancellation::CancellationScope;
use teamy_tracing::DiagnosticReport;

/// Cache expensive Figue previews only for expanded commands. The command
/// inventory and its help are invalidated together when the mounted mods change.
pub(crate) struct ShellCommandDetails<'a> {
    scope: &'a CancellationScope,
    help: &'a mut HashMap<String, Arc<RenderedCellText>>,
}

impl ShellCommandDetails<'_> {
    pub fn show_catalogue(
        ui: &mut Ui,
        snapshot: Option<&Arc<Snapshot>>,
        scope: &CancellationScope,
    ) -> Option<PortalTabOpen> {
        let id = ui.make_persistent_id("command-catalogue");
        let cached = ui.data_mut(|data| data.remove_temp::<ShellCommandCatalogue>(id));
        let mut catalogue = match ShellCommandCatalogue::for_snapshot(cached, snapshot) {
            Ok(catalogue) => catalogue,
            Err(error) => {
                show_diagnostic(ui, &DiagnosticReport::new(error));
                return None;
            }
        };
        let columns = [
            ReflectedTableColumn::new("Family", "family")
                .with_width(120.)
                .groupable(),
            ReflectedTableColumn::new("Command", "command").with_width(310.),
            ReflectedTableColumn::new("Description", "description").with_width(430.),
        ];
        let navigation = ReflectedTable::new("shell-commands", &columns)
            .without_selection()
            .with_result_count()
            .with_search_hint("Search commands, aliases and descriptions")
            .show_explorable_with_details(
                ui,
                catalogue.rows.iter(),
                |row| Id::new(row.path()),
                &mut HashMap::new(),
                |_| {},
                &mut ShellCommandDetails {
                    scope,
                    help: &mut catalogue.help,
                },
            );
        ui.data_mut(|data| data.insert_temp(id, catalogue));
        navigation
    }
}

impl<'row> ReflectedTableRowDetails<'row, PortalTabOpen> for ShellCommandDetails<'_> {
    fn height(&self, row: ReflectedValue<'row>) -> f32 {
        row.get::<ShellCommandRow>()
            .and_then(|r| self.help.get(r.path()))
            .map(|preview| (54. + preview.as_str().lines().count() as f32 * 17.).clamp(120., 340.))
            .unwrap_or(300.)
    }

    fn show(
        &mut self,
        ui: &mut Ui,
        row: ReflectedValue<'row>,
        height: f32,
    ) -> Option<PortalTabOpen> {
        let path = row.get::<ShellCommandRow>()?.path();
        if !self.help.contains_key(path) {
            let text = HelpCommand {
                command: path.split_whitespace().map(str::to_owned).collect(),
                short: false,
                text: true,
            }
            .preview(self.scope);
            match text {
                Ok(text) => {
                    self.help
                        .insert(path.to_owned(), Arc::new(RenderedCellText::new(text)));
                    ui.ctx().request_repaint();
                }
                Err(e) => {
                    show_diagnostic(ui, &DiagnosticReport::new(e));
                    return None;
                }
            }
        }
        let preview = self.help.get(path)?;
        let address = format!("{path} --help");
        ui.horizontal_wrapped(|ui| {
            ui.monospace(&address);
            if ui.small_button("Copy command").clicked() {
                ui.ctx().copy_text(address);
            }
            if ui.small_button("Copy help").clicked() {
                ui.ctx().copy_text(preview.as_str().to_owned());
            }
        });
        preview.show(
            ui,
            ScrollArea::both()
                .id_salt(("command-help", path))
                .max_height((height - 36.).max(56.)),
        );
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::Context;
    use eframe::egui::RawInput;
    use eyre::Result;
    use teamy_cancellation::CancellationToken;

    #[tokio::test]
    async fn expanding_a_command_renders_only_its_own_help_and_reuses_it() -> Result<()> {
        let mut catalog = ShellCommandCatalogue::for_snapshot(None, None)?;
        let row = catalog
            .rows
            .iter()
            .find(|row| row.path() == "safety test")
            .unwrap();
        assert!(catalog.help.is_empty());
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let mut details = ShellCommandDetails {
                    scope: &scope,
                    help: &mut catalog.help,
                };
                let ctx = Context::default();
                let frame = |details: &mut ShellCommandDetails| {
                    let value = ReflectedValue::new(row);
                    ctx.run_ui(RawInput::default(), |ui| {
                        details.show(ui, value, details.height(value));
                    })
                    .textures_delta
                    .clear();
                    details.help.get("safety test").unwrap().clone()
                };
                let first = frame(&mut details);
                assert!(first.as_str().contains("--profile"));
                assert!(first.as_str().contains("--disclose"));
                assert!(first.as_str().contains("USAGE:"));
                assert!(!first.as_str().contains('\x1b'));
                assert!(Arc::ptr_eq(&first, &frame(&mut details)));
                assert_eq!(details.help.len(), 1);
                Ok(())
            })
            .await
    }
}
