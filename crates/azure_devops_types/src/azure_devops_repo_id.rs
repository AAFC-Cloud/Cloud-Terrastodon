use arbitrary::Arbitrary;
use facet::Facet;
use uuid::Uuid;

#[derive(Debug, Eq, PartialEq, Clone, Copy, Hash, Facet, Arbitrary)]
#[facet(json::proxy = String)]
pub struct AzureDevOpsRepoId(Uuid);

cloud_terrastodon_azure_types::impl_uuid_newtype!(AzureDevOpsRepoId);
