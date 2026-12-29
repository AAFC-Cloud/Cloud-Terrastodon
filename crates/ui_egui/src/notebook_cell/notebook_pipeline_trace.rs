use super::NotebookCellOutput;
use super::NotebookOutputAction;
use super::notebook_trace_rows;
use crate::reflected_value::ReflectedValue;
use crate::response_tooltip::ResponseTooltip;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_shell::ShellPipelineTrace;
use cloud_terrastodon_ui_shell::shell_checkbox::ShellCheckbox;
use eframe::egui::Ui;
use teamy_cancellation::CancellationScope;

/// Browse the actual materialized results of the last invocation. Each side
/// has independent presentation, table, and scroll state within this run.
pub(super) fn show(
    ui: &mut Ui,
    trace: &ShellPipelineTrace,
    demo_mode: bool,
    scope: &CancellationScope,
    mut show_account: impl FnMut(&mut Ui, AzureBearerAuthenticationSelection),
) -> Option<NotebookOutputAction> {
    let id = ui.make_persistent_id("selected-stage");
    let mut selected = ui
        .data(|data| data.get_temp::<usize>(id))
        .unwrap_or_else(|| trace.steps.len().saturating_sub(1));
    if trace.steps.is_empty() {
        ui.weak("No pipeline stages completed.");
        return None;
    }
    let links_id = id.with("row-links");
    let mut show_links = ui
        .data(|data| data.get_temp::<bool>(links_id))
        .unwrap_or(true);
    let links = ui
        .horizontal_wrapped(|ui| {
            for (i, step) in trace.steps.iter().enumerate() {
                if step.input_from.is_some() {
                    ui.weak("→");
                }
                ui.selectable_value(&mut selected, i, format!("{}  {}", i + 1, step.command));
            }
            let stage = trace.steps.get(selected)?;
            let input = trace.steps.get(stage.input_from?)?;
            let origins = stage.input_rows.as_deref()?;
            if demo_mode
                || ui.max_rect().width() < 360.0
                || stage.row_count()? != origins.len()
                || input.row_count()? == 0
            {
                return None;
            }
            ui.separator();
            if ui
                .add(ShellCheckbox::new(&mut show_links, "Row links"))
                .tooltip_above("Select a row to follow it. Clear to inspect full values.")
                .changed()
            {
                ui.data_mut(|data| data.insert_temp(links_id, show_links));
            }
            show_links.then_some((input, stage, origins))
        })
        .inner;
    ui.data_mut(|data| data.insert_temp(id, selected));
    if trace.truncated {
        ui.weak(format!(
            "Only the first {} stages were captured.",
            trace.steps.len()
        ));
    }
    if let Some((before, after, origins)) = links {
        ui.push_id(("row-links", selected), |ui| {
            notebook_trace_rows::show(ui, before, after, origins);
        });
        return None;
    }
    let stage = trace.steps.get(selected)?;
    let mut show_value = |ui: &mut Ui, index: usize, side: &str| {
        let step = trace.steps.get(index)?;
        ui.push_id((side, index), |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.strong(side);
                ui.weak(&step.command);
                if let Some(value) = step
                    .output
                    .as_ref()
                    .and_then(|value| value.peek_facet_rows())
                    && let Some(summary) = ReflectedValue::from_peek(value).table_compound_summary()
                {
                    ui.weak(summary);
                }
            });
            if let Some(output) = &step.output {
                NotebookCellOutput::preview(output.clone_value(), false).show_embedded(
                    ui,
                    ui.make_persistent_id("presentation"),
                    260.0,
                    demo_mode,
                    scope,
                    &mut show_account,
                )
            } else {
                ui.weak("No visible materialized value for this stage.");
                None
            }
        })
        .inner
    };
    if let Some(input) = stage.input_from {
        if ui.available_width() >= 780.0 {
            ui.columns(2, |columns| {
                let left = show_value(&mut columns[0], input, "Input");
                let right = show_value(&mut columns[1], selected, "Output");
                left.or(right)
            })
        } else {
            let left = show_value(ui, input, "Input");
            ui.separator();
            let right = show_value(ui, selected, "Output");
            left.or(right)
        }
    } else {
        show_value(ui, selected, "Output")
    }
}
