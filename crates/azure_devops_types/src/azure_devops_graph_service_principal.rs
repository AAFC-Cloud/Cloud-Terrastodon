use crate::AzureDevOpsDescriptor;
use crate::AzureDevOpsIdentityDirectoryAlias;
use crate::AzureDevOpsIdentityDisplayName;
use crate::AzureDevOpsIdentityUrl;
use crate::AzureDevOpsReferenceLinks;
use arbitrary::Arbitrary;
use cloud_terrastodon_azure_types::EntraApplicationClientId;
use facet::Facet;

/// An application identity in [Azure DevOps Graph 7.1-preview.1](https://learn.microsoft.com/en-us/rest/api/azure/devops/graph/service-principals/list?view=azure-devops-rest-7.1#graphserviceprincipal).
#[derive(Debug, Clone, Arbitrary, Facet)]
#[facet(rename_all = "camelCase")]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct AzureDevOpsGraphServicePrincipal {
    #[facet(rename = "_links")]
    pub links: Option<AzureDevOpsReferenceLinks>,
    pub application_id: EntraApplicationClientId,
    pub descriptor: AzureDevOpsDescriptor,
    pub directory_alias: Option<AzureDevOpsIdentityDirectoryAlias>,
    pub display_name: AzureDevOpsIdentityDisplayName,
    pub domain: Option<String>,
    pub is_deleted_in_origin: Option<bool>,
    pub legacy_descriptor: Option<String>,
    pub mail_address: Option<String>,
    pub meta_type: Option<String>,
    pub origin: String,
    pub origin_id: String,
    pub principal_name: String,
    pub subject_kind: String,
    pub url: Option<AzureDevOpsIdentityUrl>,
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsGraphServicePrincipal);
cloud_terrastodon_registry::register_arbitrary!(AzureDevOpsGraphServicePrincipal);
