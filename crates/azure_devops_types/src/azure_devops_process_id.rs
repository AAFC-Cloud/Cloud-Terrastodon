use arbitrary::Arbitrary;
use facet::Facet;
use uuid::Uuid;

/// The ID of an Azure DevOps [inherited or system process](https://learn.microsoft.com/en-us/rest/api/azure/devops/processes/processes/list?view=azure-devops-rest-7.1#processinfo).
#[derive(Debug, Eq, PartialEq, Clone, Copy, Hash, Arbitrary, Facet)]
#[facet(json::proxy = String)]
pub struct AzureDevOpsProcessId(Uuid);

cloud_terrastodon_azure_types::impl_uuid_newtype!(AzureDevOpsProcessId);
cloud_terrastodon_registry::register_thing!(AzureDevOpsProcessId);
cloud_terrastodon_registry::register_arbitrary!(AzureDevOpsProcessId);
