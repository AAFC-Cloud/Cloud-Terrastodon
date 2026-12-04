use arbitrary::Arbitrary;
use facet::Facet;
use uuid::Uuid;

/// Identifies a timeline for a build.
/// [Azure DevOps Timeline API 7.1](https://learn.microsoft.com/en-us/rest/api/azure/devops/build/timeline/get?view=azure-devops-rest-7.1#timeline)
#[derive(Debug, Eq, PartialEq, Clone, Copy, Hash, Arbitrary, Facet)]
#[facet(proxy = String)]
pub struct AzureDevOpsBuildTimelineId(Uuid);

cloud_terrastodon_azure_types::impl_uuid_newtype!(AzureDevOpsBuildTimelineId);
cloud_terrastodon_registry::register_thing!(AzureDevOpsBuildTimelineId);
cloud_terrastodon_registry::register_arbitrary!(AzureDevOpsBuildTimelineId);
