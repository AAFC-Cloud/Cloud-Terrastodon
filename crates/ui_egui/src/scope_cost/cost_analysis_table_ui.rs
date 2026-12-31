use crate::portal_tab_open::PortalTabOpen;
use crate::reflected_table::ReflectedTable;
use crate::reflected_table_column::ReflectedTableColumn;
use crate::scope_cost::cost_analysis_dimension_row::CostAnalysisDimensionRow;
use crate::scope_cost::cost_analysis_resource_details::CostAnalysisResourceDetails;
use crate::scope_cost::cost_analysis_resource_row::CostAnalysisResourceRow;
use crate::scope_cost::cost_granularity_option::CostGranularityOption;
use crate::scope_cost::cost_group_by_option::CostGroupByOption;
use cloud_terrastodon_azure::AzureCostRow;
use cloud_terrastodon_azure::SubscriptionId;
use eframe::egui::Id;
use eframe::egui::Ui;
use std::collections::HashMap;

/// Render the Cost Analysis Table view:
/// - When `Group by` is `Resource` (or rows contain resource IDs), renders the expandable
///   `Date | Resource | Resource type | Location | Resource group | Cost` table whose rows
///   expand to reveal their nested `Service name | Service tier | Meter | Cost` sub-table
///   and built-in object inspector.
/// - For other dimensions, renders a flat explorable `ReflectedTable` with object inspector.
pub(crate) fn show_cost_analysis_table(
    ui: &mut Ui,
    table_id: Id,
    rows: &[AzureCostRow],
    group_by: CostGroupByOption,
    granularity: CostGranularityOption,
    fallback_subscription: Option<SubscriptionId>,
    resource_locations: &HashMap<String, String>,
) -> Option<PortalTabOpen> {
    if rows.is_empty() {
        ui.weak("No cost rows match the current timeframe and filters.");
        return None;
    }

    let use_resource_table = group_by == CostGroupByOption::Resource
        || rows
            .iter()
            .any(|row| row.resource_id.is_some() || row.resource_name.is_some());

    if use_resource_table {
        let resource_rows = CostAnalysisResourceRow::from_cost_rows(
            rows,
            granularity,
            fallback_subscription,
            resource_locations,
        );
        let columns = [
            ReflectedTableColumn::new("Date", "date")
                .with_width(104.0)
                .groupable(),
            ReflectedTableColumn::new("Resource", "resource")
                .with_width(210.0)
                .with_link("resource_target")
                .with_identifier("resource_id"),
            ReflectedTableColumn::new("Resource type", "resource_type")
                .with_width(210.0)
                .groupable(),
            ReflectedTableColumn::new("Location", "location")
                .with_width(120.0)
                .groupable(),
            ReflectedTableColumn::new("Resource group", "resource_group")
                .with_width(160.0)
                .with_link("resource_group_target")
                .groupable(),
            ReflectedTableColumn::new("Cost", "cost").with_width(110.0),
            ReflectedTableColumn::new("Meters", "meter_count")
                .with_width(76.0)
                .hidden_by_default(),
        ];
        let mut details = CostAnalysisResourceDetails;
        ReflectedTable::new(table_id.with("resource-table"), &columns)
            .without_selection()
            .with_result_count()
            .with_object_inspector()
            .with_row_expansion_controls()
            .initially_sorted_by("cost")
            .initially_descending()
            .with_search_hint("Filter resources, types, locations, or resource groups")
            .show_explorable_with_details(
                ui,
                resource_rows.iter(),
                |row| table_id.with(&row.row_key),
                &mut HashMap::new(),
                |_| {},
                &mut details,
            )
    } else {
        let dimension_rows = CostAnalysisDimensionRow::from_cost_rows(
            rows,
            group_by,
            granularity,
            fallback_subscription,
        );
        let primary_label = if group_by == CostGroupByOption::None {
            "Scope"
        } else {
            group_by.label()
        };
        let secondary_label = match group_by {
            CostGroupByOption::ServiceName | CostGroupByOption::ResourceType => "Resource group",
            _ => "Service name",
        };
        let primary_column = if group_by == CostGroupByOption::ResourceGroup {
            ReflectedTableColumn::new(primary_label, "dimension")
                .with_width(240.0)
                .with_link("resource_group_target")
                .groupable()
        } else {
            ReflectedTableColumn::new(primary_label, "dimension")
                .with_width(240.0)
                .groupable()
        };
        let columns = [
            ReflectedTableColumn::new("Date", "date")
                .with_width(104.0)
                .groupable(),
            primary_column,
            ReflectedTableColumn::new(secondary_label, "secondary")
                .with_width(180.0)
                .groupable(),
            ReflectedTableColumn::new("Cost", "cost").with_width(120.0),
            ReflectedTableColumn::new("Share", "share").with_width(84.0),
        ];
        ReflectedTable::new(table_id.with(("dimension-table", group_by)), &columns)
            .without_selection()
            .with_result_count()
            .with_object_inspector()
            .initially_sorted_by("cost")
            .initially_descending()
            .with_search_hint("Filter cost rows")
            .show_explorable(
                ui,
                &dimension_rows,
                |row| table_id.with(&row.row_key),
                &mut HashMap::new(),
            )
    }
}
