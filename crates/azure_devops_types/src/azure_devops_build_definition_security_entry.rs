use crate::AzureDevOpsIdentityDisplayName;
use crate::AzureDevOpsLegacyIdentityDescriptor;
use arbitrary::Arbitrary;
use facet::Facet;

/// One principal's allowed and denied actions for the pipeline or its project.
/// Source: [Azure DevOps Build security namespace](https://learn.microsoft.com/en-us/azure/devops/organizations/security/namespace-reference?view=azure-devops#object-level-namespaces-and-permissions).
#[derive(Debug, Clone, Arbitrary, Facet)]
pub struct AzureDevOpsBuildDefinitionSecurityEntry {
    pub identity: AzureDevOpsLegacyIdentityDescriptor,
    /// Absent when the identity could not be resolved.
    pub display_name: Option<AzureDevOpsIdentityDisplayName>,
    /// The Build namespace security token at which the entry is set.
    pub scope: String,
    pub allow: Vec<String>,
    pub deny: Vec<String>,
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsBuildDefinitionSecurityEntry);
cloud_terrastodon_registry::register_arbitrary!(AzureDevOpsBuildDefinitionSecurityEntry);
