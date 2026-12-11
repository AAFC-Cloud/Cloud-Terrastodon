use cloud_terrastodon_registry::ActionSubspace;
use facet::Facet;

/// Subspaces for listing members of an organization-scoped Azure DevOps group.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum AzureDevOpsOrganizationGroupMemberListSubspace {
    /// List direct members using a known group descriptor without listing organization groups.
    ByDescriptor,
    /// List organization groups to resolve the group selector, then list direct members.
    BySelector,
}

impl ActionSubspace for AzureDevOpsOrganizationGroupMemberListSubspace {}

cloud_terrastodon_registry::register_thing!(AzureDevOpsOrganizationGroupMemberListSubspace);
