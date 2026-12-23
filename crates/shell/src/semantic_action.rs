use crate::SemanticActionKind;
use crate::StaleSemanticAction;
use facet::Facet;
#[derive(Debug, Clone, PartialEq, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct SemanticAction {
    pub generation: u64,
    pub revision: u64,
    pub node_id: String,
    pub kind: SemanticActionKind,
    pub value: Option<String>,
}
cloud_terrastodon_registry::register_thing!(SemanticAction);
impl SemanticAction {
    pub fn validate(&self, generation: u64, revision: u64) -> Result<(), StaleSemanticAction> {
        if (self.generation, self.revision) != (generation, revision) {
            return Err(StaleSemanticAction {
                generation,
                revision,
            });
        }
        Ok(())
    }
}
#[test]
fn stale() {
    let a = SemanticAction {
        generation: 3,
        revision: 2,
        node_id: "n0".into(),
        kind: SemanticActionKind::Focus,
        value: None,
    };
    assert_eq!(a.validate(4, 2).unwrap_err().generation, 4);
    assert_eq!(a.validate(3, 3).unwrap_err().generation, 3);
}
