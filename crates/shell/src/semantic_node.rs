use crate::SemanticActionKind;
use crate::SemanticRole;
use cloud_terrastodon_execution::DisclosurePolicy;
use facet::Facet;
#[derive(Debug, Clone, PartialEq, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct SemanticNode {
    pub id: String,
    pub role: SemanticRole,
    pub name: String,
    pub name_disclosure: DisclosurePolicy,
    pub selection: Option<String>,
    pub search: Option<String>,
    pub bounds: Option<[f32; 4]>,
    pub actions: Vec<SemanticActionKind>,
}
cloud_terrastodon_registry::register_thing!(SemanticNode);
impl SemanticNode {
    pub fn guest(id: impl Into<String>, role: SemanticRole, name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            role,
            name: name.into(),
            name_disclosure: DisclosurePolicy::Hidden,
            selection: None,
            search: None,
            bounds: None,
            actions: vec![],
        }
    }
}
