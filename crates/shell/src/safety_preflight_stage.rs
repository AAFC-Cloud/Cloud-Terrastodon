use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::OperationAuthorizationDecisionRequest;
use cloud_terrastodon_execution::ResourceDescriptor;
use cloud_terrastodon_registry::TransitiveActionSubspaceSnapshot;
use facet::Facet;
/// Read-only policy inspection for a planned command.
#[derive(Debug, Clone, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct SafetyPreflightStage {
    pub command: String,
    pub operation: String,
    /// The exact effect tree supplied to the policy, when the target is known.
    pub subspace_snapshot: Option<TransitiveActionSubspaceSnapshot>,
    pub decision: String,
    pub reason: String,
    pub resources: Vec<ResourceDescriptor>,
    pub has_hidden_inputs: bool,
}
cloud_terrastodon_registry::register_thing!(SafetyPreflightStage);

impl SafetyPreflightStage {
    pub(crate) async fn preview(
        executor: &CloudTerrastodonExecutor,
        command: &str,
        request: OperationAuthorizationDecisionRequest,
        ask: bool,
        deferred: bool,
        path: &str,
    ) -> Self {
        let (result, contributions) =
            crate::ShellRuleEngine::explain(executor.preview_authorization(&request, ask)).await;
        let (decision, mut reason) = match result {
            Err(error) => ("Deny", error.to_string()),
            Ok(_) if deferred => (
                "Deferred",
                "Arguments will be checked when bound".to_owned(),
            ),
            Ok(Ok(())) => ("Permit", "Allowed by policy".to_owned()),
            Ok(Err(reason)) => ("Ask", reason),
        };
        if !contributions.is_empty() {
            reason.push_str(&format!(
                " · Rules evaluated in order · {}",
                contributions
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        Self {
            command: command.to_owned(),
            decision: decision.into(),
            reason: format!("{path}{reason}"),
            resources: request.referenced_resources().cloned().collect(),
            has_hidden_inputs: request.has_hidden_inputs(),
            operation: request.operation,
            subspace_snapshot: request.subspace_snapshot,
        }
    }
}
