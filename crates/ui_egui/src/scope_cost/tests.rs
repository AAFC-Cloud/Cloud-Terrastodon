use crate::icons::portal_target_icon_in;
use crate::portal_resource_scope::PortalResourceScope;
use crate::portal_scope_view::PortalScopeView;
use crate::portal_tab_target::PortalTabTarget;
use crate::reflected_table_row_details::ReflectedTableRowDetails;
use crate::reflected_value::ReflectedValue;
use crate::reflected_value::ReflectedValueCloudExt;
use crate::scope_cost::budget_progress_display::BudgetProgressDisplay;
use crate::scope_cost::cost_amount_display::CostAmountDisplay;
use crate::scope_cost::cost_analysis_resource_details::CostAnalysisResourceDetails;
use crate::scope_cost::cost_analysis_resource_row::CostAnalysisResourceRow;
use crate::scope_cost::cost_analysis_state::CostAnalysisState;
use crate::scope_cost::cost_analysis_ui::render_cost_analysis_view;
use crate::scope_cost::cost_chart_kind::CostChartKind;
use crate::scope_cost::cost_cli_command::cost_alert_list_cli_command;
use crate::scope_cost::cost_cli_command::cost_budget_list_cli_command;
use crate::scope_cost::cost_cli_command::cost_invoice_list_cli_command;
use crate::scope_cost::cost_cli_command::cost_query_cli_command;
use crate::scope_cost::cost_forecast_summary::CostForecastSummary;
use crate::scope_cost::cost_formatting::format_compact_currency;
use crate::scope_cost::cost_formatting::format_currency;
use crate::scope_cost::cost_formatting::nice_y_ticks;
use crate::scope_cost::cost_formatting::normalize_display_date;
use crate::scope_cost::cost_granularity_option::CostGranularityOption;
use crate::scope_cost::cost_group_by_option::CostGroupByOption;
use crate::scope_cost::cost_stacked_series::CostStackedSeries;
use crate::scope_cost::scope_budgets_ui::render_budgets_table;
use crate::scope_cost::scope_cost_alerts_ui::render_cost_alerts_table;
use crate::scope_cost::scope_invoices_ui::render_invoices_table;
use crate::scope_navigation::scope_navigation;
use crate::sidebar_state::SidebarState;
use cloud_terrastodon_auth_types::AzureBearerAuthSource;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_azure::AzureBillingAmount;
use cloud_terrastodon_azure::AzureBillingInvoice;
use cloud_terrastodon_azure::AzureBillingInvoiceProperties;
use cloud_terrastodon_azure::AzureBudget;
use cloud_terrastodon_azure::AzureBudgetNotification;
use cloud_terrastodon_azure::AzureBudgetProperties;
use cloud_terrastodon_azure::AzureBudgetSpend;
use cloud_terrastodon_azure::AzureBudgetTimePeriod;
use cloud_terrastodon_azure::AzureCostAlert;
use cloud_terrastodon_azure::AzureCostAlertDefinition;
use cloud_terrastodon_azure::AzureCostAlertProperties;
use cloud_terrastodon_azure::AzureCostForecastRow;
use cloud_terrastodon_azure::AzureCostRow;
use cloud_terrastodon_azure::AzureResourceGroupId;
use cloud_terrastodon_azure::AzureStorageAccountId;
use cloud_terrastodon_azure::ManagementGroupId;
use cloud_terrastodon_azure::ScopeImpl;
use cloud_terrastodon_azure::SubscriptionId;
use cloud_terrastodon_azure_cli::cost::AzureBillingInvoiceListArgs;
use cloud_terrastodon_azure_cli::cost::AzureCostAlertListArgs;
use cloud_terrastodon_azure_cli::cost::AzureCostBudgetListArgs;
use cloud_terrastodon_azure_cli::cost::AzureCostQueryArgs;
use eframe::egui::Context;
use eframe::egui::Id;
use eframe::egui::Pos2;
use eframe::egui::RawInput;
use eframe::egui::Rect;
use eframe::egui::Shape;
use eframe::egui::Vec2;
use eframe::egui::Visuals;
use eyre::Result;
use jiff::Timestamp;
use std::collections::HashMap;

fn rendered_texts(output: &eframe::egui::FullOutput) -> Vec<String> {
    output
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            Shape::Text(text) => Some(text.galley.text().to_owned()),
            _ => None,
        })
        .collect()
}

fn sample_cost_rows() -> Vec<AzureCostRow> {
    let sub = "00000000-0000-0000-0000-000000000001";
    let vm_id = format!(
        "/subscriptions/{sub}/resourceGroups/prod-rg/providers/Microsoft.Compute/virtualMachines/app-vm-01"
    );
    let storage_id = format!(
        "/subscriptions/{sub}/resourceGroups/data-rg/providers/Microsoft.Storage/storageAccounts/logsacct01"
    );
    vec![
        AzureCostRow {
            cost: 4.50,
            currency: "CAD".to_owned(),
            usage_date: Some("2026-12-01".to_owned()),
            resource_id: Some(vm_id.clone()),
            resource_name: Some("app-vm-01".to_owned()),
            resource_type: Some("microsoft.compute/virtualmachines".to_owned()),
            location: Some("canadacentral".to_owned()),
            resource_group: Some("prod-rg".to_owned()),
            service_name: Some("Virtual Machines".to_owned()),
            service_tier: Some("Standard".to_owned()),
            meter: Some("D2s v3".to_owned()),
            subscription_id: Some(sub.to_owned()),
            charge_type: Some("Usage".to_owned()),
        },
        AzureCostRow {
            cost: 1.50,
            currency: "CAD".to_owned(),
            usage_date: Some("2026-12-01".to_owned()),
            resource_id: Some(vm_id.clone()),
            resource_name: Some("app-vm-01".to_owned()),
            resource_type: Some("microsoft.compute/virtualmachines".to_owned()),
            location: Some("canadacentral".to_owned()),
            resource_group: Some("prod-rg".to_owned()),
            service_name: Some("Storage".to_owned()),
            service_tier: Some("Premium SSD".to_owned()),
            meter: Some("P10 Disks".to_owned()),
            subscription_id: Some(sub.to_owned()),
            charge_type: Some("Usage".to_owned()),
        },
        AzureCostRow {
            cost: 6.82,
            currency: "CAD".to_owned(),
            usage_date: Some("2026-12-02".to_owned()),
            resource_id: Some(storage_id),
            resource_name: Some("logsacct01".to_owned()),
            resource_type: Some("microsoft.storage/storageaccounts".to_owned()),
            location: Some("canadaeast".to_owned()),
            resource_group: Some("data-rg".to_owned()),
            service_name: Some("Storage".to_owned()),
            service_tier: Some("Standard LRS".to_owned()),
            meter: Some("Hot LRS Data Stored".to_owned()),
            subscription_id: Some(sub.to_owned()),
            charge_type: Some("Usage".to_owned()),
        },
    ]
}

fn sample_forecast_rows() -> Vec<AzureCostForecastRow> {
    vec![
        AzureCostForecastRow {
            cost: 6.00,
            currency: "CAD".to_owned(),
            usage_date: Some("2026-12-01".to_owned()),
            cost_status: Some("Actual".to_owned()),
            confidence_lower: None,
            confidence_upper: None,
        },
        AzureCostForecastRow {
            cost: 6.82,
            currency: "CAD".to_owned(),
            usage_date: Some("2026-12-02".to_owned()),
            cost_status: Some("Actual".to_owned()),
            confidence_lower: None,
            confidence_upper: None,
        },
        AzureCostForecastRow {
            cost: 120.00,
            currency: "CAD".to_owned(),
            usage_date: Some("2026-12-15".to_owned()),
            cost_status: Some("Forecast".to_owned()),
            confidence_lower: Some(105.0),
            confidence_upper: Some(135.0),
        },
        AzureCostForecastRow {
            cost: 125.25,
            currency: "CAD".to_owned(),
            usage_date: Some("2026-12-31".to_owned()),
            cost_status: Some("Forecast".to_owned()),
            confidence_lower: Some(110.0),
            confidence_upper: Some(140.0),
        },
    ]
}

fn sample_budgets() -> Vec<AzureBudget> {
    let mut notifications = HashMap::new();
    notifications.insert(
        "Actual_GreaterThan_80_Percent".to_owned(),
        AzureBudgetNotification {
            enabled: true,
            operator: "GreaterThan".to_owned(),
            threshold: 80.0,
            contact_emails: vec!["finops@example.invalid".to_owned()],
            contact_roles: Vec::new(),
            contact_groups: Vec::new(),
            threshold_type: Some("Actual".to_owned()),
            locale: Some("en-us".to_owned()),
            frequency: None,
        },
    );
    vec![AzureBudget {
        id: "/subscriptions/00000000-0000-0000-0000-000000000001/providers/Microsoft.Consumption/budgets/monthly-cap".to_owned(),
        name: "monthly-cap".to_owned(),
        kind: "Microsoft.Consumption/budgets".to_owned(),
        e_tag: None,
        properties: AzureBudgetProperties {
            category: "Cost".to_owned(),
            amount: 200.0,
            time_grain: "Monthly".to_owned(),
            time_period: AzureBudgetTimePeriod {
                start_date: "2026-01-01T00:00:00Z".parse::<Timestamp>().unwrap(),
                end_date: Some("2027-01-01T00:00:00Z".parse::<Timestamp>().unwrap()),
            },
            filter: None,
            current_spend: Some(AzureBudgetSpend {
                amount: 12.82,
                unit: "CAD".to_owned(),
            }),
            forecast_spend: Some(AzureBudgetSpend {
                amount: 258.07,
                unit: "CAD".to_owned(),
            }),
            notifications,
        },
    }]
}

fn sample_alerts() -> Vec<AzureCostAlert> {
    vec![AzureCostAlert {
        id: "/subscriptions/00000000-0000-0000-0000-000000000001/providers/Microsoft.CostManagement/alerts/alert-1".to_owned(),
        name: "alert-1".to_owned(),
        kind: "Microsoft.CostManagement/alerts".to_owned(),
        e_tag: None,
        properties: AzureCostAlertProperties {
            definition: Some(AzureCostAlertDefinition {
                kind: Some("Budget".to_owned()),
                category: Some("Cost".to_owned()),
                criteria: Some("CostThresholdExceeded".to_owned()),
            }),
            description: Some("Monthly budget threshold exceeded".to_owned()),
            source: Some("Preset".to_owned()),
            details: None,
            cost_entity_id: Some("monthly-cap".to_owned()),
            status: Some("Active".to_owned()),
            creation_time: Some("2026-12-10T14:22:00Z".to_owned()),
            close_time: Some("0001-01-01T00:00:00".to_owned()),
            modification_time: None,
            status_modification_user_name: None,
            status_modification_time: None,
        },
    }]
}

fn sample_invoices() -> Vec<AzureBillingInvoice> {
    vec![AzureBillingInvoice {
        id: "/providers/Microsoft.Billing/billingAccounts/default/invoices/INV-2026-11".to_owned(),
        name: "INV-2026-11".to_owned(),
        kind: "Microsoft.Billing/billingAccounts/invoices".to_owned(),
        system_data: None,
        tags: HashMap::new(),
        properties: Some(AzureBillingInvoiceProperties {
            status: Some("Paid".to_owned()),
            invoice_date: Some("2026-12-01T00:00:00Z".to_owned()),
            due_date: Some("2026-12-31T00:00:00Z".to_owned()),
            invoice_period_start_date: Some("2026-11-01T00:00:00Z".to_owned()),
            invoice_period_end_date: Some("2026-11-30T00:00:00Z".to_owned()),
            billed_amount: Some(AzureBillingAmount {
                currency: Some("CAD".to_owned()),
                value: Some(142.35),
            }),
            amount_due: Some(AzureBillingAmount {
                currency: Some("CAD".to_owned()),
                value: Some(0.0),
            }),
            document_type: Some("Invoice".to_owned()),
            ..Default::default()
        }),
    }]
}

#[test]
fn currency_and_axis_formatting_follows_symbol_rules_and_numeric_sorting() {
    assert_eq!(format_currency(12.82, "CAD"), "CA$12.82");
    assert_eq!(format_currency(1258.07, "cad"), "CA$1,258.07");
    assert_eq!(format_currency(42.5, "USD"), "$42.50");
    assert_eq!(format_currency(19.95, "EUR"), "EUR 19.95");
    assert_eq!(format_currency(-4.2, "CAD"), "-CA$4.20");
    assert_eq!(format_currency(-0.001, "USD"), "$0.00");
    assert_eq!(format_compact_currency(0.0, "CAD"), "CA$0");
    assert_eq!(format_compact_currency(250.0, "CAD"), "CA$250");
    assert_eq!(format_compact_currency(1500.0, "USD"), "$1.5k");
    assert_eq!(normalize_display_date(Some("0001-01-01T00:00:00")), "—");
    assert_eq!(
        normalize_display_date(Some("2026-12-10T14:22:00Z")),
        "2026-12-10"
    );

    let ticks = nice_y_ticks(260.0, 4);
    assert_eq!(ticks.first().copied(), Some(0.0));
    assert!(ticks.last().copied().unwrap_or(0.0) >= 260.0);

    let mut amounts = [
        CostAmountDisplay::new(100.0, "USD"),
        CostAmountDisplay::new(2.5, "USD"),
        CostAmountDisplay::new(25.0, "USD"),
    ];
    amounts.sort_by_cached_key(|value| ReflectedValue::new(value).cloud_table_sort_key());
    assert_eq!(
        amounts.iter().map(|v| v.formatted()).collect::<Vec<_>>(),
        vec!["$2.50", "$25.00", "$100.00"]
    );

    let progress = BudgetProgressDisplay {
        percent_used: Some(64.25),
        percent_forecasted: Some(110.0),
    };
    assert_eq!(
        ReflectedValue::new(&progress).cloud_table_text().as_deref(),
        Some("64.2%")
    );
    assert_eq!(
        ReflectedValue::new(&progress).cloud_table_sort_key().0,
        Some(6425)
    );
}

#[test]
fn stacked_series_buckets_top_n_plus_others_and_accumulates_daily_totals() {
    let services = [
        ("Service-A", 50.0),
        ("Service-B", 40.0),
        ("Service-C", 30.0),
        ("Service-D", 20.0),
        ("Service-E", 10.0),
    ];
    let mut rows = Vec::new();
    for (name, cost) in services {
        rows.push(AzureCostRow {
            cost,
            currency: "USD".to_owned(),
            usage_date: Some("2026-12-01".to_owned()),
            resource_id: None,
            resource_name: None,
            resource_type: None,
            location: None,
            resource_group: None,
            service_name: Some(name.to_owned()),
            service_tier: None,
            meter: None,
            subscription_id: None,
            charge_type: None,
        });
        rows.push(AzureCostRow {
            cost: cost / 2.0,
            currency: "USD".to_owned(),
            usage_date: Some("2026-12-02".to_owned()),
            resource_id: None,
            resource_name: None,
            resource_type: None,
            location: None,
            resource_group: None,
            service_name: Some(name.to_owned()),
            service_tier: None,
            meter: None,
            subscription_id: None,
            charge_type: None,
        });
    }

    let daily = CostStackedSeries::from_rows(
        &rows,
        CostGroupByOption::ServiceName,
        CostGranularityOption::Daily,
        3,
    );
    assert_eq!(daily.currency, "USD");
    assert_eq!(daily.series.len(), 4);
    assert_eq!(daily.series[0].label, "Service-A");
    assert_eq!(daily.series[1].label, "Service-B");
    assert_eq!(daily.series[2].label, "Service-C");
    assert_eq!(daily.series[3].label, "Others");
    assert!(daily.series[3].is_others);
    assert!((daily.series[3].total_cost - 45.0).abs() < 1e-6);
    assert_eq!(daily.days.len(), 2);
    assert!((daily.days[0].total_cost - 150.0).abs() < 1e-6);
    assert!((daily.days[1].total_cost - 75.0).abs() < 1e-6);

    let accumulated = CostStackedSeries::from_rows(
        &rows,
        CostGroupByOption::ServiceName,
        CostGranularityOption::Accumulated,
        3,
    );
    assert!((accumulated.days[0].total_cost - 150.0).abs() < 1e-6);
    assert!((accumulated.days[1].total_cost - 225.0).abs() < 1e-6);

    let forecast_summary = CostForecastSummary::from_rows(
        &sample_cost_rows(),
        Some(&sample_forecast_rows()),
        CostGranularityOption::Accumulated,
    );
    assert!((forecast_summary.actual_total - 12.82).abs() < 1e-6);
    assert!((forecast_summary.total_forecast.unwrap() - 258.07).abs() < 1e-6);
    assert_eq!(forecast_summary.actual_points.len(), 2);
    assert_eq!(forecast_summary.forecast_points.len(), 2);
    assert!(
        (forecast_summary
            .forecast_points
            .last()
            .unwrap()
            .cumulative_cost
            - 258.07)
            .abs()
            < 1e-6
    );
}

#[test]
fn resource_rows_group_by_date_and_resource_with_nested_meters_and_typed_links() -> Result<()> {
    let sub: SubscriptionId = "00000000-0000-0000-0000-000000000001".parse()?;
    let mut rows = sample_cost_rows();
    // Strip explicit location & resource_group on first row to verify fallback parsing & enrichment.
    let vm_id = rows[0].resource_id.clone().unwrap();
    rows[0].location = None;
    rows[0].resource_group = None;
    rows[1].location = None;

    let mut locations = HashMap::new();
    locations.insert(vm_id.to_ascii_lowercase(), "canadacentral".to_owned());

    let grouped = CostAnalysisResourceRow::from_cost_rows(
        &rows,
        CostGranularityOption::Daily,
        Some(sub),
        &locations,
    );
    assert_eq!(grouped.len(), 2);

    // Sorted by date desc -> 2026-12-02 (logsacct01) first, then 2026-12-01 (app-vm-01)
    let storage_row = &grouped[0];
    assert_eq!(storage_row.date, "2026-12-02");
    assert_eq!(storage_row.resource, "logsacct01");
    assert!(matches!(
        storage_row.resource_target,
        Some(PortalTabTarget::StorageAccount(_))
    ));
    assert_eq!(storage_row.meters.len(), 1);

    let vm_row = &grouped[1];
    assert_eq!(vm_row.date, "2026-12-01");
    assert_eq!(vm_row.resource, "app-vm-01");
    assert_eq!(vm_row.location, "canadacentral");
    assert_eq!(vm_row.resource_group, "prod-rg");
    assert_eq!(
        vm_row.resource_group_target,
        Some(AzureResourceGroupId::try_new(sub, "prod-rg")?)
    );
    assert!(matches!(
        vm_row.resource_target,
        Some(PortalTabTarget::Resource(_))
    ));
    assert!((vm_row.cost.amount - 6.00).abs() < 1e-6);
    assert_eq!(vm_row.meters.len(), 2);
    assert_eq!(vm_row.meters[0].service_name, "Virtual Machines");
    assert_eq!(vm_row.meters[0].service_tier, "Standard");
    assert_eq!(vm_row.meters[0].meter, "D2s v3");
    assert_eq!(vm_row.meters[0].cost.formatted(), "CA$4.50");
    assert_eq!(vm_row.meters[1].service_name, "Storage");
    assert_eq!(vm_row.meters[1].meter, "P10 Disks");
    assert_eq!(vm_row.meters[1].cost.formatted(), "CA$1.50");
    Ok(())
}

#[test]
fn headless_cost_analysis_renders_area_stacked_bars_and_expandable_table_in_light_and_dark()
-> Result<()> {
    let sub: SubscriptionId = "00000000-0000-0000-0000-000000000001".parse()?;
    let rows = sample_cost_rows();
    let forecast = sample_forecast_rows();
    let budgets = sample_budgets();
    let locations = HashMap::new();

    for dark in [false, true] {
        let context = Context::default();
        context.set_visuals(if dark {
            Visuals::dark()
        } else {
            Visuals::light()
        });
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1120.0, 760.0));

        // 1. Area (Accumulated) view
        let mut area_state = CostAnalysisState {
            chart: CostChartKind::Area,
            granularity: CostGranularityOption::Accumulated,
            group_by: CostGroupByOption::None,
            ..Default::default()
        };
        let mut area_out = context.run_ui(
            RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| {
                render_cost_analysis_view(
                    ui,
                    Id::new("test-cost-area"),
                    &mut area_state,
                    &rows,
                    Some(&rows),
                    Some(&rows),
                    false,
                    Some(&forecast),
                    false,
                    &budgets,
                    false,
                    Some(sub),
                    &locations,
                );
            },
        );
        area_out.textures_delta.clear();
        let area_texts = rendered_texts(&area_out);
        for expected in [
            "Actual cost",
            "CA$12.82",
            "Forecast",
            "CA$258.07",
            "CA$200.00 / mo",
            "Service name",
            "Location",
            "Resource group",
        ] {
            assert!(
                area_texts.iter().any(|text| text.contains(expected)),
                "dark={dark} Area view missing {expected:?} in {area_texts:?}"
            );
        }

        // 2. Stacked Bars view
        let mut bars_state = CostAnalysisState {
            chart: CostChartKind::StackedBars,
            granularity: CostGranularityOption::Daily,
            group_by: CostGroupByOption::ServiceName,
            ..Default::default()
        };
        let mut bars_out = context.run_ui(
            RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| {
                render_cost_analysis_view(
                    ui,
                    Id::new("test-cost-bars"),
                    &mut bars_state,
                    &rows,
                    Some(&rows),
                    Some(&rows),
                    false,
                    Some(&forecast),
                    false,
                    &budgets,
                    false,
                    Some(sub),
                    &locations,
                );
            },
        );
        bars_out.textures_delta.clear();
        let bars_texts = rendered_texts(&bars_out);
        assert!(
            bars_texts.iter().any(|text| text.contains("Storage")),
            "Stacked bars view should render Storage series legend: {bars_texts:?}"
        );
        assert!(
            bars_texts
                .iter()
                .any(|text| text.contains("Virtual Machines")),
            "Stacked bars view should render Virtual Machines series legend: {bars_texts:?}"
        );

        // 3. Table view + nested meter breakdown details
        let mut table_state = CostAnalysisState {
            chart: CostChartKind::Table,
            granularity: CostGranularityOption::Daily,
            group_by: CostGroupByOption::Resource,
            ..Default::default()
        };
        let mut table_out = context.run_ui(
            RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| {
                render_cost_analysis_view(
                    ui,
                    Id::new("test-cost-table"),
                    &mut table_state,
                    &rows,
                    Some(&rows),
                    Some(&rows),
                    false,
                    Some(&forecast),
                    false,
                    &budgets,
                    false,
                    Some(sub),
                    &locations,
                );
            },
        );
        table_out.textures_delta.clear();
        let table_texts = rendered_texts(&table_out);
        for expected in ["app-vm-01", "logsacct01", "prod-rg", "CA$6.82", "CA$6.00"] {
            assert!(
                table_texts.iter().any(|text| text.contains(expected)),
                "Table view missing {expected:?} in {table_texts:?}"
            );
        }

        // Verify nested meter sub-table renders cleanly for an expanded resource row
        let grouped = CostAnalysisResourceRow::from_cost_rows(
            &rows,
            CostGranularityOption::Daily,
            Some(sub),
            &locations,
        );
        let vm_row = grouped.iter().find(|r| r.resource == "app-vm-01").unwrap();
        let mut details = CostAnalysisResourceDetails;
        let mut details_out = context.run_ui(
            RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| {
                let value = ReflectedValue::new(vm_row);
                let height = details.height(value);
                details.show(ui, value, height);
            },
        );
        details_out.textures_delta.clear();
        let details_texts = rendered_texts(&details_out);
        for expected in [
            "Service name",
            "Service tier",
            "Meter",
            "D2s v3",
            "P10 Disks",
        ] {
            assert!(
                details_texts.iter().any(|text| text.contains(expected)),
                "Nested meter sub-table missing {expected:?} in {details_texts:?}"
            );
        }
    }
    Ok(())
}

#[test]
fn headless_budgets_alerts_and_invoices_blades_render_reflected_tables() {
    let context = Context::default();
    let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1080.0, 480.0));

    let budgets = sample_budgets();
    let mut budgets_out = context.run_ui(
        RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        },
        |ui| {
            render_budgets_table(ui, Id::new("test-budgets-table"), &budgets);
        },
    );
    budgets_out.textures_delta.clear();
    let budget_texts = rendered_texts(&budgets_out);
    for expected in ["monthly-cap", "Monthly", "CA$200.00", "CA$12.82", "6.4%"] {
        assert!(
            budget_texts.iter().any(|text| text.contains(expected)),
            "Budgets table missing {expected:?} in {budget_texts:?}"
        );
    }

    let alerts = sample_alerts();
    let mut alerts_out = context.run_ui(
        RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        },
        |ui| {
            render_cost_alerts_table(ui, Id::new("test-alerts-table"), &alerts);
        },
    );
    alerts_out.textures_delta.clear();
    let alert_texts = rendered_texts(&alerts_out);
    for expected in ["Active", "Preset", "monthly-cap", "2026-12-10"] {
        assert!(
            alert_texts.iter().any(|text| text.contains(expected)),
            "Cost alerts table missing {expected:?} in {alert_texts:?}"
        );
    }

    let invoices = sample_invoices();
    let mut invoices_out = context.run_ui(
        RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        },
        |ui| {
            render_invoices_table(ui, Id::new("test-invoices-table"), &invoices);
        },
    );
    invoices_out.textures_delta.clear();
    let invoice_texts = rendered_texts(&invoices_out);
    for expected in [
        "INV-2026-11",
        "Paid",
        "CA$142.35",
        "2026-11-01 – 2026-11-30",
    ] {
        assert!(
            invoice_texts.iter().any(|text| text.contains(expected)),
            "Invoices table missing {expected:?} in {invoice_texts:?}"
        );
    }
}

#[test]
fn scope_navigation_shows_cost_tiles_on_supported_scopes_and_invoices_only_on_subscriptions()
-> Result<()> {
    let context = Context::default();
    egui_extras::install_image_loaders(&context);
    let sub: SubscriptionId = "00000000-0000-0000-0000-000000000001".parse()?;
    let rg = AzureResourceGroupId::try_new(sub, "prod-rg")?;
    let mg = ManagementGroupId::from_name("platform-root");
    let sa = AzureStorageAccountId::try_new(rg.clone(), "syntheticstore")?;

    let render_nav_labels = |scope: &PortalResourceScope| -> Vec<String> {
        let mut sidebar = SidebarState::expanded();
        let icon = portal_target_icon_in(None, &scope.overview());
        let mut out = context.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(640.0, 720.0))),
                ..Default::default()
            },
            |ui| {
                scope_navigation(ui, scope, None, &mut sidebar, icon.clone());
            },
        );
        out.textures_delta.clear();
        rendered_texts(&out)
    };

    let sub_labels = render_nav_labels(&PortalResourceScope::Subscription(sub));
    for expected in ["Cost analysis", "Cost alerts", "Budgets", "Invoices"] {
        assert!(
            sub_labels.iter().any(|label| label == expected),
            "Subscription navigation missing {expected:?} in {sub_labels:?}"
        );
    }

    for scope in [
        PortalResourceScope::ResourceGroup(rg),
        PortalResourceScope::ManagementGroup(mg),
    ] {
        let labels = render_nav_labels(&scope);
        for expected in ["Cost analysis", "Cost alerts", "Budgets"] {
            assert!(
                labels.iter().any(|label| label == expected),
                "Scope {scope:?} missing {expected:?} in {labels:?}"
            );
        }
        assert!(
            !labels.iter().any(|label| label == "Invoices"),
            "Invoices should not appear on {scope:?}"
        );
    }

    for scope in [
        PortalResourceScope::StorageAccount(sa),
        PortalResourceScope::Resource(Box::new(ScopeImpl::from(
            "/subscriptions/00000000-0000-0000-0000-000000000001/resourceGroups/prod-rg/providers/Microsoft.Compute/virtualMachines/vm1",
        ))),
    ] {
        let labels = render_nav_labels(&scope);
        for forbidden in ["Cost analysis", "Cost alerts", "Budgets", "Invoices"] {
            assert!(
                !labels.iter().any(|label| label == forbidden),
                "Scope {scope:?} should not show {forbidden:?}"
            );
        }
    }

    assert!(PortalScopeView::CostAnalysis.supports_scope(&PortalResourceScope::Subscription(sub)));
    assert!(PortalScopeView::Invoices.supports_scope(&PortalResourceScope::Subscription(sub)));
    Ok(())
}

#[test]
fn cost_cli_commands_round_trip_through_figue_parsers() -> Result<()> {
    let sub: SubscriptionId = "00000000-0000-0000-0000-000000000001".parse()?;
    let rg = AzureResourceGroupId::try_new(sub, "prod-rg")?;
    let auth = AzureBearerAuthenticationSelection {
        account_id: "00000000-0000-0000-0000-000000000002".parse()?,
        tenant_id: "00000000-0000-0000-0000-000000000003".parse()?,
        auth_source: AzureBearerAuthSource::AzureCli,
    };

    let state = CostAnalysisState {
        group_by: CostGroupByOption::ServiceName,
        granularity: CostGranularityOption::Daily,
        ..Default::default()
    };
    let query_cmd = cost_query_cli_command(
        &PortalResourceScope::ResourceGroup(rg.clone()),
        &state,
        Some(auth),
        None,
    )?
    .unwrap();
    let query_flags: Vec<&str> = query_cmd
        .strip_prefix("ct az cost query ")
        .expect("expected ct az cost query prefix")
        .split_whitespace()
        .collect();
    let parsed_query = figue::from_slice::<AzureCostQueryArgs>(&query_flags)
        .into_result()
        .expect("cost query command should parse")
        .get();
    assert_eq!(
        parsed_query
            .resource_group
            .unwrap()
            .into_resource_group_name()
            .to_string(),
        "prod-rg"
    );

    let budget_cmd =
        cost_budget_list_cli_command(&PortalResourceScope::Subscription(sub), Some(auth), None)?
            .unwrap();
    let budget_flags: Vec<&str> = budget_cmd
        .strip_prefix("ct az cost budget list ")
        .expect("expected ct az cost budget list prefix")
        .split_whitespace()
        .collect();
    figue::from_slice::<AzureCostBudgetListArgs>(&budget_flags)
        .into_result()
        .expect("budget list command should parse");

    let alert_cmd =
        cost_alert_list_cli_command(&PortalResourceScope::Subscription(sub), Some(auth), None)?
            .unwrap();
    let alert_flags: Vec<&str> = alert_cmd
        .strip_prefix("ct az cost alert list ")
        .expect("expected ct az cost alert list prefix")
        .split_whitespace()
        .collect();
    figue::from_slice::<AzureCostAlertListArgs>(&alert_flags)
        .into_result()
        .expect("alert list command should parse");

    let invoice_cmd =
        cost_invoice_list_cli_command(&PortalResourceScope::Subscription(sub), Some(auth), None)?
            .unwrap();
    let invoice_flags: Vec<&str> = invoice_cmd
        .strip_prefix("ct az cost invoice list ")
        .expect("expected ct az cost invoice list prefix")
        .split_whitespace()
        .collect();
    figue::from_slice::<AzureBillingInvoiceListArgs>(&invoice_flags)
        .into_result()
        .expect("invoice list command should parse");

    assert!(
        cost_invoice_list_cli_command(&PortalResourceScope::ResourceGroup(rg), Some(auth), None)?
            .is_none()
    );
    Ok(())
}
