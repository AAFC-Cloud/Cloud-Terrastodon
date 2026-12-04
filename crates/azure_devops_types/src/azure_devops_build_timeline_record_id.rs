use arbitrary::Arbitrary;
use facet::Facet;
use uuid::Uuid;

/// Identifies a record within a build timeline.
/// [Azure DevOps Timeline API 7.1](https://learn.microsoft.com/en-us/rest/api/azure/devops/build/timeline/get?view=azure-devops-rest-7.1#timelinerecord)
#[derive(Debug, Eq, PartialEq, Clone, Copy, Hash, Arbitrary, Facet)]
#[facet(json::proxy = String)]
pub struct AzureDevOpsBuildTimelineRecordId(Uuid);

cloud_terrastodon_azure_types::impl_uuid_newtype!(AzureDevOpsBuildTimelineRecordId);
cloud_terrastodon_registry::register_thing!(AzureDevOpsBuildTimelineRecordId);
cloud_terrastodon_registry::register_arbitrary!(AzureDevOpsBuildTimelineRecordId);
