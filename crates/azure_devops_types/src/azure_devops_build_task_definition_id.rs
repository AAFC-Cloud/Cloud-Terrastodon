use arbitrary::Arbitrary;
use facet::Facet;
use uuid::Uuid;

/// Identifies a task definition used by a build timeline record.
/// [Azure DevOps TaskReference 7.1](https://learn.microsoft.com/en-us/rest/api/azure/devops/build/timeline/get?view=azure-devops-rest-7.1#taskreference)
#[derive(Debug, Eq, PartialEq, Clone, Copy, Hash, Arbitrary, Facet)]
#[facet(json::proxy = String)]
pub struct AzureDevOpsBuildTaskDefinitionId(Uuid);

cloud_terrastodon_azure_types::impl_uuid_newtype!(AzureDevOpsBuildTaskDefinitionId);
cloud_terrastodon_registry::register_thing!(AzureDevOpsBuildTaskDefinitionId);
cloud_terrastodon_registry::register_arbitrary!(AzureDevOpsBuildTaskDefinitionId);
