use crate::AzureDevOpsBuildDefinitionSecurityEntry;
use arbitrary::Arbitrary;
use facet::Facet;

/// The [Build namespace ACLs](https://learn.microsoft.com/en-us/azure/devops/organizations/security/namespace-reference?view=azure-devops#object-level-namespaces-and-permissions)
/// for a pipeline and the associated project when inheritance applies.
/// Entries report assignments at each scope; effective permissions also depend
/// on group membership and Azure DevOps' evaluation rules.
#[derive(Debug, Clone, Arbitrary, Facet)]
pub struct AzureDevOpsBuildDefinitionSecurityReport {
    pub token: String,
    /// Absent when the service returned no pipeline-specific ACL.
    pub inherit_permissions: Option<bool>,
    pub entries: Vec<AzureDevOpsBuildDefinitionSecurityEntry>,
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsBuildDefinitionSecurityReport);
cloud_terrastodon_registry::register_arbitrary!(AzureDevOpsBuildDefinitionSecurityReport);
