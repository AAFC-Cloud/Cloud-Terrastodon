use crate::portal_resource_scope::PortalResourceScope;
use crate::scope_tags_browser::supports_tags;
use facet::Facet;

/// A destination within the selected Azure scope's workspace.
#[derive(Clone, Copy, Debug, Eq, Facet, PartialEq, Hash)]
#[repr(u8)]
pub enum PortalScopeView {
    ActivityLog,
    AccessControl,
    Tags,
    StorageExplorer,
    Networking,
    CostAnalysis,
    CostAlerts,
    Budgets,
    Invoices,
}

impl PortalScopeView {
    pub fn label(self) -> &'static str {
        match self {
            Self::ActivityLog => "Activity log",
            Self::AccessControl => "Access control (IAM)",
            Self::Tags => "Tags",
            Self::StorageExplorer => "Storage Explorer",
            Self::Networking => "Networking",
            Self::CostAnalysis => "Cost analysis",
            Self::CostAlerts => "Cost alerts",
            Self::Budgets => "Budgets",
            Self::Invoices => "Invoices",
        }
    }

    /// True when this scope blade is valid for `scope`.
    #[must_use]
    pub fn supports_scope(self, scope: &PortalResourceScope) -> bool {
        match self {
            Self::ActivityLog | Self::AccessControl => true,
            Self::Tags => supports_tags(scope),
            Self::StorageExplorer | Self::Networking => {
                matches!(scope, PortalResourceScope::StorageAccount(_))
            }
            Self::CostAnalysis | Self::CostAlerts | Self::Budgets => matches!(
                scope,
                PortalResourceScope::ManagementGroup(_)
                    | PortalResourceScope::Subscription(_)
                    | PortalResourceScope::ResourceGroup(_)
            ),
            Self::Invoices => matches!(scope, PortalResourceScope::Subscription(_)),
        }
    }
}
