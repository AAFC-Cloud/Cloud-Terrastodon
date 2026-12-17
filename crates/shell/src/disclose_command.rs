use crate::RulePhase;
use cloud_terrastodon_registry::canonical_operation_name;
use facet::Facet;
impl DiscloseCommand {
    pub(crate) fn phase(operation: &str) -> RulePhase {
        if operation == canonical_operation_name(Self::SHAPE) {
            RulePhase::Disclosure
        } else {
            RulePhase::Admission
        }
    }
}
/// Request authorization to release this exact projection.
#[derive(Clone, Facet)]
pub struct DiscloseCommand {}
cloud_terrastodon_registry::register_thing!(DiscloseCommand);
cloud_terrastodon_registry::register_agent_command!(DiscloseCommand, ask_by_default: true, effects = []);
