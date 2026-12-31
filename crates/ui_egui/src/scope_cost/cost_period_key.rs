use crate::portal_resource_scope::PortalResourceScope;
use cloud_terrastodon_azure::CostManagementExportType;
use cloud_terrastodon_azure::CostManagementTimeframeType;
use jiff::civil::Date;

/// Cache key identifying a Cost Management scope, timeframe, and cost metric.
#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub(crate) struct CostPeriodKey {
    pub scope: PortalResourceScope,
    pub timeframe: CostManagementTimeframeType,
    pub custom_from: Option<Date>,
    pub custom_to: Option<Date>,
    pub cost_type: CostManagementExportType,
}
