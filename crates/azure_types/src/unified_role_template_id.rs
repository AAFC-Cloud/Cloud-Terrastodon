use arbitrary::Arbitrary;
use facet::Facet;

/// Optional cross-directory [templateId](https://learn.microsoft.com/en-us/graph/api/resources/unifiedroledefinition?view=graph-rest-beta#properties).
/// Custom role creators can supply their own identifier.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Arbitrary, Facet)]
#[facet(transparent)]
pub struct UnifiedRoleTemplateId(pub String);

cloud_terrastodon_registry::register_thing!(UnifiedRoleTemplateId);
cloud_terrastodon_registry::register_arbitrary!(UnifiedRoleTemplateId);
