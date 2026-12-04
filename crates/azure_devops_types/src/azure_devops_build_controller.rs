use crate::AzureDevOpsReferenceLinks;
use arbitrary::Arbitrary;
use facet::Facet;
use jiff::Timestamp;

/// A legacy XAML build controller.
/// [Azure DevOps Builds List 7.1](https://learn.microsoft.com/en-us/rest/api/azure/devops/build/builds/list?view=azure-devops-rest-7.1#buildcontroller)
#[derive(Debug, Clone, PartialEq, Eq, Arbitrary, Facet)]
#[facet(rename_all = "camelCase")]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct AzureDevOpsBuildController {
    pub id: i32,
    pub name: String,
    pub description: Option<String>,
    pub status: Option<String>,
    pub enabled: Option<bool>,
    pub created_date: Option<Timestamp>,
    pub updated_date: Option<Timestamp>,
    pub uri: Option<String>,
    pub url: Option<String>,
    #[facet(rename = "_links")]
    pub links: Option<AzureDevOpsReferenceLinks>,
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsBuildController);
cloud_terrastodon_registry::register_arbitrary!(AzureDevOpsBuildController);
