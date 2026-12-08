use cloud_terrastodon_registry::ActionSubspace;
use facet::Facet;

/// Action subspaces of [`crate::AzureDevOpsGroupsListRequest`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum AzureDevOpsGroupsListSubspace {
    /// Resolve project graph groups directly from a project UUID without listing organization projects.
    ById,
    /// List organization projects to resolve a project name, then list its graph groups.
    ByName,
}

impl ActionSubspace for AzureDevOpsGroupsListSubspace {}

cloud_terrastodon_registry::register_thing!(AzureDevOpsGroupsListSubspace);
