use cloud_terrastodon_execution::OperationAuthorizationPermitDetails;
use cloud_terrastodon_shell::ShellRuleExpression;

/// An approval that records a scoped permit or saves a `ct` shell authorization rule.
#[derive(Clone)]
pub(super) enum AgentChatPipelinePermission {
    SaveRule(ShellRuleExpression),
    RecordPermit(Box<OperationAuthorizationPermitDetails>),
}
