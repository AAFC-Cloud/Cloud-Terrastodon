use crate::AgentProfileSummary;
use crate::AgentRuleRecord;
use crate::NotebookSummary;
use facet::Facet;

/// A profile's rules and the notebooks using it, including those following
/// the workspace selection when this is the active profile.
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
pub struct AgentProfileDetails {
    pub profile: AgentProfileSummary,
    pub rules: Vec<AgentRuleRecord>,
    pub notebooks: Vec<NotebookSummary>,
}
cloud_terrastodon_registry::register_thing!(AgentProfileDetails);
