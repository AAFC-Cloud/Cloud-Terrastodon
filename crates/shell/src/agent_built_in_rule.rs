use cloud_terrastodon_auth_types::AgentDefaultRules;
use facet::Facet;

/// Persisted implementations of shipped argument rules. Retain each variant's
/// meaning so a pending replacement can coexist with its reviewed revision.
#[derive(Debug, Clone, Copy, Eq, PartialEq, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum AgentBuiltInRule {
    AzureExplicitIdentity,
    AzureDevopsExplicitIdentity,
}

impl AgentBuiltInRule {
    // This baseline stays fixed as future shipped revisions are added.
    pub(crate) const BASELINE: [Self; 2] = [
        Self::AzureExplicitIdentity,
        Self::AzureDevopsExplicitIdentity,
    ];

    pub(crate) const SHIPPED: [(Self, u32); 2] = [
        (Self::AzureExplicitIdentity, 1),
        (Self::AzureDevopsExplicitIdentity, 1),
    ];

    pub(crate) fn id(self) -> &'static str {
        match self {
            Self::AzureExplicitIdentity => "built-in:azure-explicit-identity",
            Self::AzureDevopsExplicitIdentity => "built-in:azure-devops-explicit-identity",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::AzureExplicitIdentity => "Require an explicit Azure account and tenant.",
            Self::AzureDevopsExplicitIdentity => {
                "Require an explicit Azure DevOps account and a tenant or PAT selection."
            }
        }
    }

    pub(crate) fn enabled(self, rules: AgentDefaultRules) -> bool {
        match self {
            Self::AzureExplicitIdentity => rules.azure_explicit_identity,
            Self::AzureDevopsExplicitIdentity => rules.azure_devops_explicit_identity,
        }
    }

    pub(crate) fn enable(self, rules: &mut AgentDefaultRules) {
        match self {
            Self::AzureExplicitIdentity => rules.azure_explicit_identity = true,
            Self::AzureDevopsExplicitIdentity => rules.azure_devops_explicit_identity = true,
        }
    }
}
