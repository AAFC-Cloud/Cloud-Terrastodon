use facet::Facet;

/// Shipped agent argument rules. Missing settings inherit the shipped defaults.
#[derive(Debug, Clone, Copy, Eq, PartialEq, Facet)]
pub struct AgentDefaultRules {
    /// Require both Azure bearer selectors before resolving a configured identity.
    #[facet(default = true)]
    pub azure_explicit_identity: bool,
    /// Require an account and either a tenant or explicit PAT selection for Azure DevOps.
    #[facet(default = true)]
    pub azure_devops_explicit_identity: bool,
}

impl Default for AgentDefaultRules {
    fn default() -> Self {
        Self {
            azure_explicit_identity: true,
            azure_devops_explicit_identity: true,
        }
    }
}
