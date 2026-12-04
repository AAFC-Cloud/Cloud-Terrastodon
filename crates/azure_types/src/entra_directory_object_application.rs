use crate::EntraApplicationObjectId;
use arbitrary::Arbitrary;
use facet::Facet;

/// Identity fields of a [Microsoft Graph application](https://learn.microsoft.com/en-us/graph/api/resources/application?view=graph-rest-1.0)
/// returned as a directory object, including limited-information responses.
#[derive(Debug, Clone, Eq, PartialEq, Arbitrary, Facet)]
#[facet(rename_all = "camelCase")]
pub struct EntraDirectoryObjectApplication {
    pub id: EntraApplicationObjectId,
    pub display_name: Option<String>,
}

cloud_terrastodon_registry::register_thing!(EntraDirectoryObjectApplication);
cloud_terrastodon_registry::register_arbitrary!(EntraDirectoryObjectApplication);
