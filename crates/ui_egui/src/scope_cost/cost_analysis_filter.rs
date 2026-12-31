use crate::scope_cost::cost_formatting::parse_arm_resource_metadata;
use crate::scope_cost::cost_group_by_option::CostGroupByOption;
use cloud_terrastodon_azure::AzureCostRow;

/// Active client-side dimension filters selected from breakdown cards or chart legend.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct CostAnalysisFilter {
    pub service_name: Option<String>,
    pub location: Option<String>,
    pub resource_group: Option<String>,
    pub legend_series: Option<String>,
}

impl CostAnalysisFilter {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.service_name.is_none()
            && self.location.is_none()
            && self.resource_group.is_none()
            && self.legend_series.is_none()
    }

    pub fn clear(&mut self) {
        self.service_name = None;
        self.location = None;
        self.resource_group = None;
        self.legend_series = None;
    }

    #[must_use]
    pub fn matches_row(&self, row: &AzureCostRow, group_by: CostGroupByOption) -> bool {
        if let Some(expected) = &self.service_name {
            let actual = row.service_name.as_deref().unwrap_or("Unassigned");
            if !actual.eq_ignore_ascii_case(expected) {
                return false;
            }
        }
        if let Some(expected) = &self.location {
            let actual = row.location.as_deref().unwrap_or("Unassigned");
            if !actual.eq_ignore_ascii_case(expected) {
                return false;
            }
        }
        if let Some(expected) = &self.resource_group {
            let derived = row
                .resource_group
                .as_deref()
                .map(str::to_owned)
                .or_else(|| {
                    row.resource_id
                        .as_deref()
                        .and_then(|id| parse_arm_resource_metadata(id).2)
                });
            let actual = derived.as_deref().unwrap_or("Unassigned");
            if !actual.eq_ignore_ascii_case(expected) {
                return false;
            }
        }
        if let Some(expected) = &self.legend_series
            && expected != "Others"
            && !group_by.row_label(row).eq_ignore_ascii_case(expected)
        {
            return false;
        }
        true
    }
}
