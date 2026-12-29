use crate::app::MyApp;
use crate::azure_account_management::sign_in_again_button;
use crate::icons::page_icon;
use crate::inventory_table::show_inventory_result_count;
use crate::portal_page::PortalPage;
use crate::reflected_table::ReflectedTable;
use crate::reflected_table_column::ReflectedTableColumn;
use crate::workers::load_resource_groups::load_resource_groups;
use cloud_terrastodon_azure::AzureResourceGroup;
use cloud_terrastodon_azure::SubscriptionId;
use cloud_terrastodon_command::app_work::Loadable;
use eframe::egui::Id;
use eframe::egui::Ui;
use teamy_tracing::gui::DiagnosticReportView;

pub fn resource_groups_ui(app: &mut MyApp, ui: &mut Ui) {
    show_resource_groups(app, ui, None);
}

pub(crate) fn resource_groups_for_subscription_ui(
    app: &mut MyApp,
    ui: &mut Ui,
    subscription: SubscriptionId,
) {
    show_resource_groups(app, ui, Some(subscription));
}

fn show_resource_groups(app: &mut MyApp, ui: &mut Ui, subscription: Option<SubscriptionId>) {
    if app.show_azure_authentication_required(ui) {
        return;
    }
    if matches!(app.azure.resource_groups, Loadable::NotLoaded) {
        load_resource_groups(app, false);
    }

    match &app.azure.resource_groups {
        Loadable::Loaded { value, .. } => {
            let groups = value.clone();
            if let Some(id) = subscription {
                let groups = groups.get_for_subscription(&id);
                show_loaded_resource_groups(app, ui, groups.into_iter(), subscription);
            } else {
                show_loaded_resource_groups(
                    app,
                    ui,
                    groups.values().map(|group| group.as_ref()),
                    subscription,
                );
            }
        }
        Loadable::Failed { error, .. } => {
            ui.label("Resource groups could not be loaded.");
            let sign_in = sign_in_again_button(ui);
            ui.collapsing("Error details", |ui| {
                DiagnosticReportView::new(error).show(ui)
            });
            if sign_in {
                app.open_selected_account_sign_in();
            }
        }
        Loadable::NotLoaded | Loadable::Loading { .. } => {
            ui.spinner();
        }
    }
}

pub(crate) fn resource_group_columns(include_subscription: bool) -> Vec<ReflectedTableColumn> {
    let mut columns = vec![
        ReflectedTableColumn::new("Name", "name")
            .with_link("id")
            .with_icon(|_, _| Some(page_icon(PortalPage::ResourceGroups))),
    ];
    if include_subscription {
        columns.push(
            ReflectedTableColumn::new("Subscription", "subscription_name")
                .with_width(220.0)
                .with_link("id.subscription_id")
                .groupable(),
        );
    }
    columns.push(
        ReflectedTableColumn::new("Location", "location")
            .with_width(132.0)
            .groupable(),
    );
    columns
}

fn show_loaded_resource_groups<'a>(
    app: &mut MyApp,
    ui: &mut Ui,
    groups: impl ExactSizeIterator<Item = &'a AzureResourceGroup> + Clone,
    subscription: Option<SubscriptionId>,
) {
    let columns = resource_group_columns(subscription.is_none());
    let id = Id::new((
        "resource-groups",
        app.azure.account_generation,
        subscription,
    ));
    let table = ReflectedTable::new(id, &columns);
    let browser = &mut app.azure.resource_group_browser;
    let filters = match subscription {
        Some(id) => browser.subscription_filters.entry(id).or_default(),
        None => &mut browser.filters,
    };
    if filters.show(ui, groups.clone(), subscription.is_none()) {
        table.reset_selection_anchor(ui);
    }
    let total = groups.len();
    let rows: Vec<_> = filters.filter(groups).collect();
    show_inventory_result_count(ui, id, rows.len(), total);
    if rows.is_empty() {
        ui.label(match (total, subscription) {
            (0, Some(_)) => "This subscription has no visible resource groups.",
            (0, None) => "This account has no visible resource groups.",
            _ => "No resource groups match these filters.",
        });
    } else if let Some(target) = table.show(
        ui,
        rows,
        |group| Id::new(&group.id),
        &mut app.azure.checkboxes,
    ) {
        target.apply(app);
    }
}
