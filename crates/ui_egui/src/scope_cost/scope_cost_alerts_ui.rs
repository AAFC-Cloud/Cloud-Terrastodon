use crate::app::MyApp;
use crate::diagnostic_page::show_diagnostic;
use crate::portal_resource_scope::PortalResourceScope;
use crate::portal_tab_open::PortalTabOpen;
use crate::reflected_table::ReflectedTable;
use crate::reflected_table_column::ReflectedTableColumn;
use crate::reflected_value::ReflectedValue;
use crate::response_tooltip::ResponseTooltip;
use crate::scope_cost::cost_alert_table_row::CostAlertTableRow;
use crate::scope_cost::cost_cli_command::cost_alert_list_cli_command;
use crate::scope_cost::scope_cost_loaders::load_scope_cost_alerts;
use cloud_terrastodon_azure::AzureCostAlert;
use cloud_terrastodon_command::app_work::Loadable;
use eframe::egui::Button;
use eframe::egui::Color32;
use eframe::egui::Id;
use eframe::egui::RichText;
use eframe::egui::Ui;
use std::collections::HashMap;
use std::sync::Arc;

/// Azure Cost Management Alerts blade for Management Group, Subscription, and Resource Group scopes.
pub(crate) fn scope_cost_alerts_ui(app: &mut MyApp, ui: &mut Ui, scope: &PortalResourceScope) {
    if !app.azure.scope_cost.alerts.contains_key(scope) {
        load_scope_cost_alerts(app, scope, false);
    }

    let authentication = app.ready_azure_authentication();
    let account_alias = authentication
        .and_then(|selection| {
            app.account_picker
                .catalogue
                .as_ref()
                .ok()?
                .by_id(selection.account_id)
                .ok()
        })
        .map(|profile| profile.alias.clone());
    let cli_command = cost_alert_list_cli_command(scope, authentication, account_alias.as_ref())
        .ok()
        .flatten();

    let is_loading = matches!(
        app.azure.scope_cost.alerts.get(scope),
        Some(Loadable::Loading { .. })
    );
    let summary_counts = app
        .azure
        .scope_cost
        .alerts
        .get(scope)
        .and_then(Loadable::as_loaded)
        .map(|value| {
            let active = value
                .iter()
                .filter(|alert| {
                    alert
                        .properties
                        .status
                        .as_deref()
                        .is_some_and(|status| status.eq_ignore_ascii_case("Active"))
                })
                .count();
            (value.len(), active)
        });

    let mut refresh = false;
    ui.horizontal_wrapped(|ui| {
        ui.strong("Cost alerts");
        if let Some((total, active)) = summary_counts {
            ui.weak(format!("{total} total · {active} active"));
        }
        if ui
            .add_enabled(!is_loading, Button::new("Refresh"))
            .tooltip_above("Invalidate cached cost alerts and reload")
            .clicked()
        {
            refresh = true;
        }
        if ui
            .add_enabled(cli_command.is_some(), Button::new("Copy CLI"))
            .tooltip_above(cli_command.as_deref().unwrap_or("CLI command unavailable"))
            .clicked()
            && let Some(command) = &cli_command
        {
            ui.ctx().copy_text(command.clone());
        }
    });
    ui.add_space(6.0);

    let table_id =
        ui.make_persistent_id(("scope-cost-alerts", app.azure.account_generation, scope));
    let mut open_target = None;
    match app.azure.scope_cost.alerts.get(scope) {
        Some(Loadable::Loaded { value, .. }) => {
            let alerts = Arc::clone(value);
            if alerts.is_empty() {
                ui.weak("No Cost Management alerts were returned for this scope.");
            } else {
                open_target = render_cost_alerts_table(ui, table_id, &alerts);
            }
        }
        Some(Loadable::Failed { error, .. }) => {
            ui.label("Could not load Azure Cost Management alerts for this scope.");
            if ui.button("Retry").clicked() {
                refresh = true;
            }
            ui.collapsing("Error details", |ui| {
                show_diagnostic(ui, error);
            });
        }
        None | Some(Loadable::NotLoaded | Loadable::Loading { .. }) => {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Loading cost alerts…");
            });
        }
    }

    if let Some(open) = open_target {
        open.apply(app);
    }
    if refresh {
        load_scope_cost_alerts(app, scope, true);
    }
}

/// Pure headless-testable Cost Alerts table renderer.
pub(crate) fn render_cost_alerts_table(
    ui: &mut Ui,
    table_id: Id,
    alerts: &[AzureCostAlert],
) -> Option<PortalTabOpen> {
    let rows = CostAlertTableRow::from_alerts(alerts);
    let columns = [
        ReflectedTableColumn::new("Status", "status")
            .with_width(104.0)
            .with_cell_renderer(render_alert_status)
            .groupable(),
        ReflectedTableColumn::new("Source", "source")
            .with_width(110.0)
            .groupable(),
        ReflectedTableColumn::new("Entity", "entity").with_width(180.0),
        ReflectedTableColumn::new("Description", "description").with_width(320.0),
        ReflectedTableColumn::new("Created", "created").with_width(104.0),
        ReflectedTableColumn::new("Closed", "closed").with_width(104.0),
        ReflectedTableColumn::new("Category", "category")
            .with_width(110.0)
            .groupable()
            .hidden_by_default(),
    ];
    ReflectedTable::new(table_id, &columns)
        .without_selection()
        .with_result_count()
        .with_object_inspector()
        .initially_sorted_by("created")
        .initially_descending()
        .with_search_hint("Filter cost alerts")
        .show_explorable(ui, &rows, |row| table_id.with(&row.id), &mut HashMap::new())
}

fn render_alert_status(ui: &mut Ui, cell: ReflectedValue<'_>) {
    let Some(status) = cell.get::<String>() else {
        return;
    };
    let dark = ui.visuals().dark_mode;
    let color = match status.to_ascii_lowercase().as_str() {
        "active" => {
            if dark {
                Color32::from_rgb(240, 118, 108)
            } else {
                Color32::from_rgb(197, 15, 31)
            }
        }
        "resolved" => {
            if dark {
                Color32::from_rgb(112, 206, 134)
            } else {
                Color32::from_rgb(16, 124, 16)
            }
        }
        "dismissed" | "overridden" => ui.visuals().weak_text_color(),
        _ => ui.visuals().text_color(),
    };
    ui.label(RichText::new(status).color(color).strong());
}
