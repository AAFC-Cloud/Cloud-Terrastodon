use crate::AzureDevOpsBuildValidationResult;
use arbitrary::Arbitrary;
use facet::Facet;

/// A service validation outcome for a proposed build.
/// [Azure DevOps Builds List 7.1](https://learn.microsoft.com/en-us/rest/api/azure/devops/build/builds/list?view=azure-devops-rest-7.1#buildrequestvalidationresult)
#[derive(Debug, Clone, PartialEq, Eq, Arbitrary, Facet)]
#[facet(rename_all = "camelCase")]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct AzureDevOpsBuildRequestValidation {
    pub message: String,
    pub result: AzureDevOpsBuildValidationResult,
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsBuildRequestValidation);
cloud_terrastodon_registry::register_arbitrary!(AzureDevOpsBuildRequestValidation);
