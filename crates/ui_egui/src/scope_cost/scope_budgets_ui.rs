use crate::app::MyApp;
use crate::diagnostic_page::show_diagnostic;
use crate::portal_resource_scope::PortalResourceScope;
use crate::portal_tab_open::PortalTabOpen;
use crate::reflected_table::ReflectedTable;
use crate::reflected_table_column::ReflectedTableColumn;
use crate::response_tooltip::ResponseTooltip;
use crate::scope_cost::budget_progress_display::BudgetProgressDisplay;
use crate::scope_cost::budget_table_row::BudgetTableRow;
use crate::scope_cost::cost_cli_command::cost_budget_list_cli_command;
use crate::scope_cost::scope_cost_loaders::load_scope_budgets;
use cloud_terrastodon_azure::AzureBudget;
use cloud_terrastodon_command::app_work::Loadable;
use eframe::egui::Button;
use eframe::egui::Id;
use eframe::egui::Ui;
use std::collections::HashMap;
use std::sync::Arc;

/// Azure Consumption Budgets blade for Management Group, Subscription, and Resource Group scopes.
pub(crate) fn scope_budgets_ui(app: &mut MyApp, ui: &mut Ui, scope: &PortalResourceScope) {
    if !app.azure.scope_cost.budgets.contains_key(scope) {
        load_scope_budgets(app, scope, false);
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
    let cli_command = cost_budget_list_cli_command(scope, authentication, account_alias.as_ref())
        .ok()
        .flatten();

    let is_loading = matches!(
        app.azure.scope_cost.budgets.get(scope),
        Some(Loadable::Loading { .. })
    );
    let loaded_count = app
        .azure
        .scope_cost
        .budgets
        .get(scope)
        .and_then(Loadable::as_loaded)
        .map(|value| value.len());

    let mut refresh = false;
    ui.horizontal_wrapped(|ui| {
        ui.strong("Budgets");
        if let Some(count) = loaded_count {
            ui.weak(if count == 1 {
                "1 budget".to_owned()
            } else {
                format!("{count} budgets")
            });
        }
        if ui
            .add_enabled(!is_loading, Button::new("Refresh"))
            .tooltip_above("Invalidate cached budgets and reload")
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

    let table_id = ui.make_persistent_id(("scope-budgets", app.azure.account_generation, scope));
    let mut open_target = None;
    match app.azure.scope_cost.budgets.get(scope) {
        Some(Loadable::Loaded { value, .. }) => {
            let budgets = Arc::clone(value);
            if budgets.is_empty() {
                ui.weak("No Azure Consumption budgets are configured at this scope.");
            } else {
                open_target = render_budgets_table(ui, table_id, &budgets);
            }
        }
        Some(Loadable::Failed { error, .. }) => {
            ui.label("Could not load Azure Consumption budgets for this scope.");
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
                ui.label("Loading budgets…");
            });
        }
    }

    if let Some(open) = open_target {
        open.apply(app);
    }
    if refresh {
        load_scope_budgets(app, scope, true);
    }
}

/// Pure headless-testable Budgets table renderer.
pub(crate) fn render_budgets_table(
    ui: &mut Ui,
    table_id: Id,
    budgets: &[AzureBudget],
) -> Option<PortalTabOpen> {
    let rows = BudgetTableRow::from_budgets(budgets);
    let columns = [
        ReflectedTableColumn::new("Name", "name").with_width(180.0),
        ReflectedTableColumn::new("Time grain", "time_grain")
            .with_width(108.0)
            .groupable(),
        ReflectedTableColumn::new("Budget amount", "budget_amount").with_width(120.0),
        ReflectedTableColumn::new("Current spend", "current_spend").with_width(120.0),
        ReflectedTableColumn::new("Forecast spend", "forecast_spend").with_width(120.0),
        ReflectedTableColumn::new("% used", "percent_used")
            .with_width(150.0)
            .with_cell_renderer(BudgetProgressDisplay::render_cell),
        ReflectedTableColumn::new("Period start", "period_start").with_width(102.0),
        ReflectedTableColumn::new("Period end", "period_end").with_width(102.0),
        ReflectedTableColumn::new("Notifications", "notifications").with_width(96.0),
        ReflectedTableColumn::new("Category", "category")
            .with_width(96.0)
            .groupable()
            .hidden_by_default(),
    ];
    ReflectedTable::new(table_id, &columns)
        .without_selection()
        .with_result_count()
        .with_object_inspector()
        .initially_sorted_by("percent_used")
        .initially_descending()
        .with_search_hint("Filter budgets")
        .show_explorable(ui, &rows, |row| table_id.with(&row.id), &mut HashMap::new())
}
