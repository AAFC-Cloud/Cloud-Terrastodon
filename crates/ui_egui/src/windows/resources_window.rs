use crate::app::MyApp;
use crate::azure_account_management::sign_in_again_button;
use crate::diagnostic_page::show_diagnostic;
use crate::inventory_table::show_inventory_result_count;
use crate::portal_filter_chip::portal_filter_chip;
use crate::portal_page::PortalPage;
use crate::portal_search::portal_search;
use crate::portal_tab_open::PortalTabOpen;
use crate::reflected_table::ReflectedTable;
use crate::reflected_table_column::ReflectedTableColumn;
use crate::registry_view::RegistryView;
use crate::resource_inventory::ResourceInventory;
use crate::resource_inventory_grouping::ResourceInventoryGrouping;
use crate::resource_inventory_row::ResourceInventoryRow;
use crate::workers::load_subscriptions::load_subscriptions;
use cloud_terrastodon_azure::AzureResourceListRequest;
use cloud_terrastodon_azure::AzureStorageAccount;
use cloud_terrastodon_azure::Resource;
use cloud_terrastodon_azure::ResourceType;
use cloud_terrastodon_azure::Scope;
use cloud_terrastodon_azure::ScopeImpl;
use cloud_terrastodon_azure::SubscriptionId;
use cloud_terrastodon_command::app_work::Loadable;
use cloud_terrastodon_command::app_work::LoadableWorkBuilder;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_registry::RegisteredShape;
use cloud_terrastodon_ui_shell::shell_checkbox::ShellCheckbox;
use eframe::egui::Align;
use eframe::egui::Color32;
use eframe::egui::ComboBox;
use eframe::egui::Id;
use eframe::egui::Layout;
use eframe::egui::ScrollArea;
use eframe::egui::Ui;
use facet::Facet;
use std::collections::HashMap;
use std::collections::HashSet;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

/// Browse the current account's inventory using local search and scope filters.
pub fn resources_ui(app: &mut MyApp, ui: &mut Ui) {
    if app.current_page() == PortalPage::StorageAccounts {
        let shape = RegisteredShape::from_shape(Vec::<Arc<AzureStorageAccount>>::SHAPE);
        let response = ui
            .link(shape.shape().to_string())
            .on_hover_text("Inspect the storage account collection in Registry");
        if let Some(open) = PortalTabOpen::from_navigation_response(&response, || {
            RegistryView::Definition(shape).target()
        }) && open.apply(app)
        {
            return;
        }
    }
    let kind = app.current_page().resource_type();
    resources_filtered_ui(app, ui, kind.as_ref());
}

pub(crate) fn resources_of_type_ui(app: &mut MyApp, ui: &mut Ui, kind: &ResourceType) {
    resources_filtered_ui(app, ui, Some(kind));
}

fn resources_filtered_ui(app: &mut MyApp, ui: &mut Ui, kind: Option<&ResourceType>) {
    if app.show_azure_authentication_required(ui) {
        return;
    }
    if matches!(app.azure.resources, Loadable::NotLoaded) {
        load_resources(app, false);
    }

    ui.horizontal(|ui| {
        let selected_count = app
            .azure
            .subscriptions
            .as_loaded()
            .map(|subscriptions| {
                subscriptions
                    .iter()
                    .filter(|subscription| {
                        app.azure
                            .checkboxes
                            .get(&Id::new(subscription.id))
                            .copied()
                            .unwrap_or(false)
                    })
                    .count()
            })
            .unwrap_or(0);
        let subscription_label = match selected_count {
            0 => "All subscriptions".to_owned(),
            1 => "1 subscription selected".to_owned(),
            count => format!("{count} subscriptions selected"),
        };
        portal_filter_chip(ui, subscription_label, |ui| {
            if matches!(app.azure.subscriptions, Loadable::NotLoaded) {
                load_subscriptions(app);
            }
            match &app.azure.subscriptions {
                Loadable::Loaded {
                    value: subscriptions,
                    ..
                } => {
                    let subscriptions = Rc::clone(subscriptions);
                    // These are the same selections shown by Starting Points and Selected Items.
                    if ui.button("Show all subscriptions").clicked() {
                        for subscription in subscriptions.iter() {
                            *app.checkbox_for(subscription.id) = false;
                        }
                    }
                    ui.separator();
                    ScrollArea::vertical().max_height(280.0).show(ui, |ui| {
                        for subscription in subscriptions.iter() {
                            ui.add(ShellCheckbox::new(
                                app.checkbox_for(subscription.id),
                                subscription.name.as_str(),
                            ));
                        }
                    });
                    ui.small("With no subscriptions selected, all subscriptions are shown.");
                }
                Loadable::Failed { error, .. } => {
                    ui.label(format!("Could not load subscriptions: {error}"));
                    if ui.button("Retry loading subscriptions").clicked() {
                        load_subscriptions(app);
                    }
                }
                Loadable::NotLoaded | Loadable::Loading { .. } => {
                    ui.spinner();
                    ui.label("Loading subscriptions…");
                }
            }
        });
        if !app.azure.resource_search.is_empty() && ui.button("Clear search").clicked() {
            app.azure.resource_search.clear();
        }
    });
    let search = app.azure.resource_search.trim().to_lowercase();
    if let Some(resources) = inventory(app, ui) {
        let selected_subscriptions: HashSet<_> = app
            .azure
            .subscriptions
            .as_loaded()
            .into_iter()
            .flat_map(|subscriptions| subscriptions.iter())
            .filter(|subscription| {
                app.azure.checkboxes.get(&Id::new(subscription.id)) == Some(&true)
            })
            .map(|subscription| subscription.id)
            .collect();
        show_inventory(
            app,
            ui,
            &resources,
            kind,
            None,
            &search,
            &selected_subscriptions,
        );
    }
}

pub(crate) fn scoped_resources_ui(app: &mut MyApp, ui: &mut Ui, scope: &ScopeImpl) {
    if matches!(app.azure.resources, Loadable::NotLoaded) {
        load_resources(app, false);
    }
    let filter_id = ui.id().with(("scoped-resource-filter", scope));
    let mut search = ui
        .data(|data| data.get_temp::<String>(filter_id))
        .unwrap_or_default();
    if portal_search(ui, &mut search, "Filter resources", 260.0).changed() {
        ui.data_mut(|data| data.insert_temp(filter_id, search.clone()));
    }
    if let Some(resources) = inventory(app, ui) {
        show_inventory(
            app,
            ui,
            &resources,
            None,
            Some(scope),
            &search.trim().to_lowercase(),
            &HashSet::new(),
        );
    }
}

fn inventory(app: &mut MyApp, ui: &mut Ui) -> Option<Arc<Vec<Arc<Resource>>>> {
    match &app.azure.resources {
        Loadable::Loaded { value, .. } => Some(Arc::clone(value)),
        Loadable::NotLoaded | Loadable::Loading { .. } => {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Loading resources…");
            });
            None
        }
        Loadable::Failed { error, .. } => {
            ui.colored_label(
                Color32::from_rgb(164, 38, 44),
                "Resources could not be loaded.",
            );
            let (retry, sign_in) = ui
                .horizontal(|ui| (ui.button("Retry").clicked(), sign_in_again_button(ui)))
                .inner;
            ui.collapsing("Error details", |ui| {
                show_diagnostic(ui, error);
            });
            if retry {
                load_resources(app, true);
            } else if sign_in {
                app.open_selected_account_sign_in();
            }
            None
        }
    }
}

fn show_inventory(
    app: &mut MyApp,
    ui: &mut Ui,
    resources: &Arc<Vec<Arc<Resource>>>,
    kind: Option<&ResourceType>,
    scope: Option<&ScopeImpl>,
    search: &str,
    selected_subscriptions: &HashSet<SubscriptionId>,
) {
    let inventory_id = Id::new((
        "resource-inventory",
        app.current_page().title(),
        scope,
        kind,
    ));
    let mut columns = vec![
        ReflectedTableColumn::new("Name", "name")
            .with_link("id")
            .with_icon(ResourceInventoryRow::icon),
        ReflectedTableColumn::new("Type", "type_label")
            .with_width(176.0)
            .with_link("kind"),
    ];
    if !matches!(scope, Some(ScopeImpl::ResourceGroup(_))) {
        columns.push(
            ReflectedTableColumn::new("Resource group", "group_name")
                .with_width(168.0)
                .with_link("group_id"),
        );
    }
    columns.push(ReflectedTableColumn::new("Location", "location").with_width(134.0));
    if scope.is_none() {
        columns.push(
            ReflectedTableColumn::new("Subscription", "subscription_name")
                .with_width(168.0)
                .with_link("subscription_id"),
        );
    }
    let view = inventory_id.with(app.azure.account_generation);
    let table = ReflectedTable::new(view, &columns);
    let subscriptions = app.azure.subscriptions.as_loaded();
    let inventory = ResourceInventory::get_or_build(
        app.azure
            .resource_inventories
            .entry(app.tabs.active_pane())
            .or_default(),
        resources,
        subscriptions,
        view,
        search,
        selected_subscriptions,
        || {
            let mut subscription_names: HashMap<_, _> = resources
                .iter()
                .filter_map(|resource| match &resource.id {
                    ScopeImpl::Subscription(id) => {
                        Some((*id, resource.display_name().unwrap_or(&resource.name)))
                    }
                    _ => None,
                })
                .collect();
            subscription_names.extend(
                subscriptions
                    .into_iter()
                    .flat_map(|subscriptions| subscriptions.iter())
                    .map(|subscription| (subscription.id, subscription.name.as_str())),
            );
            let mut total = 0;
            let rows = resources
                .iter()
                .filter_map(|resource| {
                    if kind.is_some_and(|kind| kind != &resource.kind) {
                        return None;
                    }
                    let id = resource.id.expanded_form();
                    let (subscription, group) = ResourceInventoryRow::ancestors(&id);
                    if scope.is_some_and(|scope| {
                        !ResourceInventoryRow::belongs_to(
                            &resource.id,
                            subscription,
                            group.as_ref(),
                            scope,
                        )
                    }) {
                        return None;
                    }
                    total += 1;
                    if !selected_subscriptions.is_empty()
                        && !subscription.is_some_and(|id| selected_subscriptions.contains(&id))
                    {
                        return None;
                    }
                    let row = ResourceInventoryRow::new(
                        resource,
                        subscription,
                        subscription.and_then(|id| subscription_names.get(&id).copied()),
                        group,
                    );
                    table.matches_search(&row, search).then_some(row)
                })
                .collect();
            (rows, total)
        },
    );

    let grouping_id = ui.make_persistent_id(inventory_id.with("grouping"));
    let previous_grouping = ui.data(|data| data.get_temp::<ResourceInventoryGrouping>(grouping_id));
    let mut grouping = previous_grouping;
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ComboBox::from_id_salt(grouping_id)
                .selected_text(grouping.map_or("None", ResourceInventoryGrouping::label))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut grouping, None, "None");
                    for option in ResourceInventoryGrouping::ALL {
                        ui.selectable_value(&mut grouping, Some(option), option.label());
                    }
                });
            ui.label("Group by");
        });
    });
    if grouping != previous_grouping {
        ui.data_mut(|data| match grouping {
            Some(grouping) => {
                data.insert_temp(grouping_id, grouping);
            }
            None => data.remove::<ResourceInventoryGrouping>(grouping_id),
        });
    }
    show_inventory_result_count(ui, inventory_id, inventory.row_count(), inventory.total);
    if inventory.row_count() == 0 {
        ui.label("No resources match this view.");
    }
    if grouping != previous_grouping {
        table.reset_selection_anchor(ui);
    }
    if let Some(navigation) = inventory.show(ui, &table, &mut app.azure.checkboxes, grouping) {
        navigation.apply(app);
    }
}

pub(crate) fn load_resources(app: &mut MyApp, refresh: bool) {
    let Some(authentication) = app.ready_azure_authentication() else {
        return;
    };
    let executor = app.executor.clone();
    let work_cache = app.work_cache.clone();
    let cancellation = executor.cancellation().clone();
    let generation = app.azure.account_generation;
    let started_at = Instant::now();
    let enqueue_result = LoadableWorkBuilder::<MyApp, _>::new()
        .description("Fetch resources")
        .setter(move |app, resources| {
            if let Some(azure) = app.azure_content_mut(generation) {
                azure.resources = resources;
                azure.resource_inventories.clear();
            }
        })
        .work(async move |scope| {
            let executor = work_cache.job_executor(&executor.with_cancellation_scope(scope))?;
            Ok(Arc::new(
                AzureResourceListRequest { authentication }
                    .execute(&executor)
                    .with_invalidation(refresh)
                    .await?,
            ))
        })
        .build()
        .enqueue(
            &app.work_tracker.clone(),
            app.tx.clone(),
            app,
            &cancellation,
        );
    if let Err(error) = enqueue_result {
        app.azure.resource_inventories.clear();
        app.azure.resources = Loadable::Failed {
            error: error.into(),
            started_at,
            finished_at: Instant::now(),
        };
    }
}
