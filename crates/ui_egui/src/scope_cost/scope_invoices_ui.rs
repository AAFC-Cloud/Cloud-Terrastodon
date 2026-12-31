use crate::app::MyApp;
use crate::diagnostic_page::show_diagnostic;
use crate::portal_resource_scope::PortalResourceScope;
use crate::portal_tab_open::PortalTabOpen;
use crate::reflected_table::ReflectedTable;
use crate::reflected_table_column::ReflectedTableColumn;
use crate::reflected_value::ReflectedValue;
use crate::response_tooltip::ResponseTooltip;
use crate::scope_cost::cost_cli_command::cost_invoice_list_cli_command;
use crate::scope_cost::invoice_table_row::InvoiceTableRow;
use crate::scope_cost::scope_cost_loaders::load_subscription_invoices;
use cloud_terrastodon_azure::AzureBillingInvoice;
use cloud_terrastodon_azure::SubscriptionId;
use cloud_terrastodon_command::app_work::Loadable;
use eframe::egui::Button;
use eframe::egui::Color32;
use eframe::egui::Id;
use eframe::egui::RichText;
use eframe::egui::Ui;
use std::collections::HashMap;
use std::sync::Arc;

/// Azure Billing Invoices blade for Subscription scopes.
pub(crate) fn scope_invoices_ui(app: &mut MyApp, ui: &mut Ui, subscription_id: SubscriptionId) {
    if !app.azure.scope_cost.invoices.contains_key(&subscription_id) {
        load_subscription_invoices(app, subscription_id, false);
    }

    let scope = PortalResourceScope::Subscription(subscription_id);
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
    let cli_command = cost_invoice_list_cli_command(&scope, authentication, account_alias.as_ref())
        .ok()
        .flatten();

    let is_loading = matches!(
        app.azure.scope_cost.invoices.get(&subscription_id),
        Some(Loadable::Loading { .. })
    );
    let loaded_count = app
        .azure
        .scope_cost
        .invoices
        .get(&subscription_id)
        .and_then(Loadable::as_loaded)
        .map(|value| value.len());

    let mut refresh = false;
    ui.horizontal_wrapped(|ui| {
        ui.strong("Invoices");
        if let Some(count) = loaded_count {
            ui.weak(if count == 1 {
                "1 invoice".to_owned()
            } else {
                format!("{count} invoices")
            });
        }
        if ui
            .add_enabled(!is_loading, Button::new("Refresh"))
            .tooltip_above("Invalidate cached invoices and reload")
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

    let table_id = ui.make_persistent_id((
        "scope-invoices",
        app.azure.account_generation,
        subscription_id,
    ));
    let mut open_target = None;
    match app.azure.scope_cost.invoices.get(&subscription_id) {
        Some(Loadable::Loaded { value, .. }) => {
            let invoices = Arc::clone(value);
            if invoices.is_empty() {
                ui.weak("No Azure Billing invoices were returned for this subscription.");
            } else {
                open_target = render_invoices_table(ui, table_id, &invoices);
            }
        }
        Some(Loadable::Failed { error, .. }) => {
            ui.label("Could not load Azure Billing invoices for this subscription.");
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
                ui.label("Loading invoices…");
            });
        }
    }

    if let Some(open) = open_target {
        open.apply(app);
    }
    if refresh {
        load_subscription_invoices(app, subscription_id, true);
    }
}

/// Pure headless-testable Invoices table renderer.
pub(crate) fn render_invoices_table(
    ui: &mut Ui,
    table_id: Id,
    invoices: &[AzureBillingInvoice],
) -> Option<PortalTabOpen> {
    let rows = InvoiceTableRow::from_invoices(invoices);
    let columns = [
        ReflectedTableColumn::new("Invoice name", "invoice_name").with_width(180.0),
        ReflectedTableColumn::new("Status", "status")
            .with_width(104.0)
            .with_cell_renderer(render_invoice_status)
            .groupable(),
        ReflectedTableColumn::new("Invoice date", "invoice_date").with_width(108.0),
        ReflectedTableColumn::new("Due date", "due_date").with_width(108.0),
        ReflectedTableColumn::new("Billed amount", "billed_amount").with_width(126.0),
        ReflectedTableColumn::new("Amount due", "amount_due").with_width(126.0),
        ReflectedTableColumn::new("Period", "period").with_width(196.0),
        ReflectedTableColumn::new("Document type", "document_type")
            .with_width(120.0)
            .groupable()
            .hidden_by_default(),
    ];
    ReflectedTable::new(table_id, &columns)
        .without_selection()
        .with_result_count()
        .with_object_inspector()
        .initially_sorted_by("invoice_date")
        .initially_descending()
        .with_search_hint("Filter invoices")
        .show_explorable(ui, &rows, |row| table_id.with(&row.id), &mut HashMap::new())
}

fn render_invoice_status(ui: &mut Ui, cell: ReflectedValue<'_>) {
    let Some(status) = cell.get::<String>() else {
        return;
    };
    let dark = ui.visuals().dark_mode;
    let color = match status.to_ascii_lowercase().as_str() {
        "paid" => {
            if dark {
                Color32::from_rgb(112, 206, 134)
            } else {
                Color32::from_rgb(16, 124, 16)
            }
        }
        "pastdue" | "overdue" => {
            if dark {
                Color32::from_rgb(240, 118, 108)
            } else {
                Color32::from_rgb(197, 15, 31)
            }
        }
        "due" => {
            if dark {
                Color32::from_rgb(240, 178, 84)
            } else {
                Color32::from_rgb(176, 98, 0)
            }
        }
        _ => ui.visuals().text_color(),
    };
    ui.label(RichText::new(status).color(color).strong());
}
