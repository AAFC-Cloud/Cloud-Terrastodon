use crate::SemanticNode;
use cloud_terrastodon_execution::CallerPrincipal;
use cloud_terrastodon_execution::DisclosurePolicy;
use facet::Facet;
use std::collections::HashSet;
#[derive(Debug, Clone, PartialEq, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct PaneSemanticsSnapshot {
    pub generation: u64,
    pub revision: u64,
    pub root: String,
    pub focused: Option<String>,
    pub nodes: Vec<SemanticNode>,
}
cloud_terrastodon_registry::register_thing!(PaneSemanticsSnapshot);
impl PaneSemanticsSnapshot {
    pub fn project_for_caller(
        &self,
        caller: &CallerPrincipal,
        authorized_nodes: &HashSet<String>,
    ) -> Self {
        if caller.is_human() {
            return self.clone();
        }
        let mut result = self.clone();
        result.root.clear();
        result.focused = None;
        for (i, node) in result.nodes.iter_mut().enumerate() {
            let opaque = format!("n{i}");
            if node.id == self.root {
                result.root = opaque.clone()
            }
            if self.focused.as_ref() == Some(&node.id) {
                result.focused = Some(opaque.clone())
            }
            if node.name_disclosure == DisclosurePolicy::Hidden
                || !authorized_nodes.contains(&node.id)
            {
                node.name.clear();
                node.selection = None;
                node.search = None;
                node.bounds = None;
            }
            node.id = opaque;
        }
        result
    }
}
#[test]
fn projection() {
    use crate::SemanticRole;
    let mut node = SemanticNode::guest("secret-id", SemanticRole::Pane, "secret");
    assert_eq!(node.name_disclosure, DisclosurePolicy::Hidden);
    node.selection = Some("secret".into());
    node.search = node.selection.clone();
    node.bounds = Some([1.; 4]);
    let s = PaneSemanticsSnapshot {
        generation: 4,
        revision: 1,
        root: node.id.clone(),
        focused: Some(node.id.clone()),
        nodes: vec![node],
    };
    let allowed = HashSet::from([s.root.clone()]);
    let p = s.project_for_caller(&CallerPrincipal::AnonymousAgent, &allowed);
    assert!(!facet_json::to_string(&p).unwrap().contains("secret"));
    assert!(p.nodes[0].bounds.is_none());
    assert_eq!(s.project_for_caller(&CallerPrincipal::Human, &allowed), s);
}
