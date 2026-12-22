use crate::CommandProfileId;
use crate::RuleMatchPreview;
use crate::RuleVerdict;
use cloud_terrastodon_execution::ExecutionOrigin;
use facet::Facet;

/// Static decisions for one potential stage. Neither a saved approval nor a
/// result from executing the command contributes to these verdicts.
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
pub struct RuleTestResult {
    pub profile: CommandProfileId,
    pub command: String,
    pub origin: ExecutionOrigin,
    pub execute: RuleVerdict,
    pub disclose: RuleVerdict,
    pub effective_execute: RuleVerdict,
    pub effective_disclose: RuleVerdict,
    /// Independent revision previews, only when requested with --explain.
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub rules: Option<Vec<RuleMatchPreview>>,
}
cloud_terrastodon_registry::register_thing!(RuleTestResult);
