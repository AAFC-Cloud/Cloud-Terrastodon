use crate::notebook_cell::NotebookCellOutput;
use crate::notebook_cell::NotebookOutputAction;
use crate::notebook_variable_row::NotebookVariableRow;
use crate::portal_tab_open::PortalTabOpen;
use crate::reflected_table::ReflectedTable;
use crate::reflected_table_column::ReflectedTableColumn;
use crate::reflected_table_row_details::ReflectedTableRowDetails;
use crate::reflected_value::ReflectedValue;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_shell::ShellPipelineShape;
use cloud_terrastodon_shell::ShellVariables;
use eframe::egui::Button;
use eframe::egui::Id;
use eframe::egui::TextEdit;
use eframe::egui::Ui;
use std::collections::HashMap;
use std::sync::Arc;
use teamy_cancellation::CancellationScope;

/// Expanded bindings keep their value and schema views separate. Editing
/// the bindings waits until the table has released its borrowed values.
pub(crate) struct NotebookVariableDetails<'a> {
    variables: &'a ShellVariables,
    demo_mode: bool,
    scope: &'a CancellationScope,
    show_account: &'a mut dyn FnMut(&mut Ui, AzureBearerAuthenticationSelection),
    action: Option<NotebookOutputAction>,
    heights: HashMap<Id, f32>,
    rename: Option<(String, String)>,
    remove: Option<String>,
}

impl NotebookVariableDetails<'_> {
    const MAX_HEIGHT: f32 = 420.0;

    pub fn reveal(ui: &Ui, name: String) {
        ui.data_mut(|d| d.insert_temp(ui.id().with("reveal-variable"), name));
    }

    pub fn show_variables(
        ui: &mut Ui,
        variables: &mut ShellVariables,
        demo_mode: bool,
        scope: &CancellationScope,
        mut edited: impl FnMut(String, Option<String>),
        mut show_account: impl FnMut(&mut Ui, AzureBearerAuthenticationSelection),
    ) -> Option<NotebookOutputAction> {
        ui.heading("Variables");
        let error_id = ui.make_persistent_id("variable-error");
        if let Some(error) = ui.data(|data| data.get_temp::<String>(error_id)) {
            ui.colored_label(ui.visuals().error_fg_color, error);
        }
        let rows_id = ui.make_persistent_id(("variable-rows", demo_mode));
        let version = variables.bindings_revision();
        let rows = ui
            .data(|data| data.get_temp::<(u64, Arc<Vec<NotebookVariableRow>>)>(rows_id))
            .filter(|(revision, _)| *revision == version)
            .map(|(_, rows)| rows)
            .unwrap_or_else(|| {
                let rows = Arc::new(
                    variables
                        .iter()
                        .map(|(name, value)| NotebookVariableRow::new(name, value, demo_mode))
                        .collect::<Vec<_>>(),
                );
                ui.data_mut(|data| data.insert_temp(rows_id, (version, rows.clone())));
                rows
            });
        if rows.is_empty() {
            ui.weak("Assign a value in a cell to inspect it here.");
            return None;
        }
        let heights_id = ui.make_persistent_id("variable-heights");
        let mut details = NotebookVariableDetails {
            variables,
            demo_mode,
            scope,
            show_account: &mut show_account,
            action: None,
            rename: None,
            remove: None,
            heights: ui
                .data_mut(|data| data.remove_temp(heights_id))
                .unwrap_or_default(),
        };
        let columns = [
            ReflectedTableColumn::new("Name", "name").with_width(155.0),
            ReflectedTableColumn::new("Data type", "data_type")
                .with_width(230.0)
                .groupable(),
            ReflectedTableColumn::new("Preview", "preview").with_width(320.0),
        ];
        let table = ReflectedTable::new("notebook-variables", &columns)
            .without_selection()
            .with_result_count()
            .with_search_hint("Search variables, types or previews");
        if let Some(name) =
            ui.data_mut(|d| d.remove_temp::<String>(ui.id().with("reveal-variable")))
        {
            table.set_search_text(ui, name);
        }
        let navigation = table.show_explorable_with_details(
            ui,
            rows.iter(),
            |row| Id::new(&row.name),
            &mut HashMap::new(),
            |_| {},
            &mut details,
        );
        ui.data_mut(|data| data.insert_temp(heights_id, details.heights));
        let navigation = navigation
            .map(NotebookOutputAction::Open)
            .or(details.action);
        let result = if let Some((old, name)) = details.rename {
            variables
                .rename(&old, &name)
                .inspect(|_| edited(old, Some(name)))
        } else if let Some(name) = details.remove {
            variables.remove(&name);
            edited(name, None);
            Ok(())
        } else {
            return navigation;
        };
        ui.data_mut(|data| match result {
            Ok(()) => data.remove::<String>(error_id),
            Err(error) => {
                data.insert_temp(error_id, format!("{error:#}"));
            }
        });
        ui.ctx().request_repaint();
        navigation
    }
}

impl<'row> ReflectedTableRowDetails<'row, PortalTabOpen> for NotebookVariableDetails<'_> {
    fn height(&self, row: ReflectedValue<'row>) -> f32 {
        row.get::<NotebookVariableRow>()
            .and_then(|row| self.heights.get(&Id::new(&row.name)).copied())
            .unwrap_or(148.0)
    }

    fn show(
        &mut self,
        ui: &mut Ui,
        row: ReflectedValue<'row>,
        height: f32,
    ) -> Option<PortalTabOpen> {
        let binding = row.get::<NotebookVariableRow>()?;
        let name = &binding.name;
        let value = self.variables.get(name)?;
        let shape = ShellPipelineShape::from_output(value);
        let top = ui.next_widget_position().y;
        let view_id = ui.make_persistent_id("show-shape");
        let mut show_shape = shape.is_some()
            && ui
                .data(|data| data.get_temp::<bool>(view_id))
                .unwrap_or_default();
        let draft_id = ui.make_persistent_id("rename");
        let mut draft = ui
            .data(|data| data.get_temp::<String>(draft_id))
            .unwrap_or_else(|| name.clone());
        ui.horizontal_wrapped(|ui| {
            ui.dnd_drag_source(ui.id().with("drag-variable"), name.clone(), |ui| {
                ui.label("Drag to input")
            });
            ui.selectable_value(&mut show_shape, false, "Value");
            ui.add_enabled_ui(shape.is_some(), |ui| {
                ui.selectable_value(&mut show_shape, true, "Shape");
            });
            ui.separator();
            if ui
                .add(TextEdit::singleline(&mut draft).desired_width(145.0))
                .changed()
            {
                ui.data_mut(|data| data.insert_temp(draft_id, draft.clone()));
            }
            if ui
                .add_enabled(name != &draft, Button::new("Rename"))
                .clicked()
            {
                self.rename = Some((name.clone(), draft));
            }
            if ui.button("Remove").clicked() {
                self.remove = Some(name.clone());
            }
        });
        ui.data_mut(|data| data.insert_temp(view_id, show_shape));
        let revision = self.variables.bindings_revision();
        let output = if show_shape {
            let cache_id = ui.make_persistent_id("variable-shape");
            if let Some((version, cached)) =
                ui.data(|data| data.get_temp::<(u64, Arc<CliOutput>)>(cache_id))
                && version == revision
            {
                cached.clone_value()
            } else {
                match shape?.describe(2, self.scope) {
                    Ok(types) => {
                        let output = CliOutput::facet(types);
                        ui.data_mut(|data| {
                            data.insert_temp(cache_id, (revision, Arc::new(output.clone_value())))
                        });
                        output
                    }
                    Err(error) => {
                        ui.colored_label(ui.visuals().error_fg_color, format!("{error:#}"));
                        return None;
                    }
                }
            }
        } else {
            value.clone_receipt()
        };
        // Measure against the full allowance so a compact row can grow again
        // when switching to a longer value, opening a tree, or changing tabs.
        let remaining = Self::MAX_HEIGHT - (ui.next_widget_position().y - top) - 12.0;
        let presentation = ui.make_persistent_id(("variable-format", show_shape));
        let action = ui
            .push_id((show_shape, revision, self.demo_mode), |ui| {
                NotebookCellOutput::preview(output, false).show_embedded(
                    ui,
                    presentation,
                    remaining,
                    self.demo_mode,
                    self.scope,
                    &mut self.show_account,
                )
            })
            .inner;
        let measured = (ui.next_widget_position().y - top + 12.0).clamp(90.0, Self::MAX_HEIGHT);
        if (height - measured).abs() > 1.0 {
            self.heights.insert(Id::new(name), measured);
            ui.ctx().request_repaint();
        }
        match action {
            Some(NotebookOutputAction::Open(open)) => Some(open),
            Some(action) => {
                self.action = Some(action);
                None
            }
            None => None,
        }
    }
}
