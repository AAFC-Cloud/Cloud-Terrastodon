use cloud_terrastodon_registry::ActionSubspace;
use facet::Facet;

/// Subspaces for listing members of a project-scoped Azure DevOps group.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum AzureDevOpsGroupMemberListSubspace {
    /// List direct members using a known group descriptor without listing project groups.
    ByDescriptor,
    /// List project groups by project UUID to resolve the group selector, then list direct members.
    ByProjectId,
    /// List projects and project groups to resolve the project name and group selector, then list direct members.
    ByProjectName,
}

impl ActionSubspace for AzureDevOpsGroupMemberListSubspace {}

cloud_terrastodon_registry::register_thing!(AzureDevOpsGroupMemberListSubspace);
