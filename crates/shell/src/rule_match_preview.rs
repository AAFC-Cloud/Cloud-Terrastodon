use crate::AgentApprovalPolicy;
use crate::AgentRuleId;
use crate::AgentRuleState;
use crate::CommandProfileId;
use crate::RuleVerdict;
use crate::ShellRuleEngine;
use crate::ShellRuleExpression;
use cloud_terrastodon_execution::AuthorizationDecisionRequest;
use cloud_terrastodon_execution::OperationAuthorizationDecision;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use jiff::Timestamp;
use teamy_cancellation::CancellationScope;

/// Isolated effect of a single rule revision. An inactive revision can
/// match without contributing authority. No argument values or free-form
/// evaluation errors are exposed by the preview.
#[derive(Debug, Clone, Eq, PartialEq, Facet)]
pub struct RuleMatchPreview {
    pub id: AgentRuleId,
    pub revision: u32,
    pub state: AgentRuleState,
    /// None means the expression could not be evaluated. Abstain means
    /// the expression ran and did not make a decision.
    pub verdict: Option<RuleVerdict>,
    /// Explains when a matching `Permit` verdict cannot authorize execution on
    /// its own, such as a revoked resource or an unowned resource missing a
    /// matching resource grant.
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub limitation: Option<String>,
}

impl RuleMatchPreview {
    pub fn matches(&self) -> bool {
        self.verdict.is_some_and(|v| v != RuleVerdict::Abstain)
    }
}

impl AgentApprovalPolicy {
    /// Inspect the entire profile without applying precedence, publishing
    /// decisions, recording history or inspecting/consuming saved permits.
    /// Only enabled rules can affect the chat baseline. A proposal
    /// must never make another rule appear to have granted access.
    pub async fn preview_rules(
        &self,
        profile: &CommandProfileId,
        request: &AuthorizationDecisionRequest,
        now: Timestamp,
        cancellation: &CancellationScope,
    ) -> Result<Vec<RuleMatchPreview>> {
        ensure!(
            !request.has_hidden_inputs(),
            "Rule previews are unavailable for hidden inputs"
        );
        let records = self.profile_records(profile)?;
        let mut rows = Vec::with_capacity(records.len());
        let mut chat_access = false;
        for baseline in [false, true] {
            for record in records
                .iter()
                .filter(|r| (r.id.as_str() == ShellRuleExpression::CHAT_SCOPE_ID) == baseline)
            {
                for revision in std::iter::once(&record.current).chain(&record.previous) {
                    cancellation.bail_if_cancelled()?;
                    let mut verdict = None;
                    let mut limitation = None;
                    if revision.diagnostic.is_none()
                        && let Some(expression) = revision.definition.shell_expression()
                        && let Ok((decision, granted)) = ShellRuleEngine::evaluate_expression(
                            &record.id,
                            expression,
                            request,
                            now,
                            cancellation,
                            chat_access,
                        )
                        .await
                    {
                        if revision.state == AgentRuleState::Enabled && request.is_execution() {
                            chat_access |= granted;
                        }
                        limitation = preview_limitation(request, decision.as_ref());
                        verdict = Some(
                            decision
                                .as_ref()
                                .map_or(RuleVerdict::Abstain, RuleVerdict::from),
                        );
                    }
                    rows.push(RuleMatchPreview {
                        id: record.id.clone(),
                        revision: revision.revision,
                        state: revision.state,
                        verdict,
                        limitation,
                    });
                }
            }
        }
        cancellation.bail_if_cancelled()?;
        Ok(rows)
    }

    /// Run the inspector from a blocking GUI job.
    pub fn preview_rules_sync(
        &self,
        profile: &CommandProfileId,
        request: &AuthorizationDecisionRequest,
        cancellation: &CancellationScope,
    ) -> Result<Vec<RuleMatchPreview>> {
        futures::executor::block_on(self.preview_rules(
            profile,
            request,
            Timestamp::now(),
            cancellation,
        ))
    }
}

cloud_terrastodon_registry::register_thing!(RuleMatchPreview);

fn preview_limitation(
    request: &AuthorizationDecisionRequest,
    decision: Option<&OperationAuthorizationDecision>,
) -> Option<String> {
    let AuthorizationDecisionRequest::Execution(exec) = request else {
        return None;
    };
    let Some(OperationAuthorizationDecision::Permit(grant)) = decision else {
        return None;
    };
    if let Some(revoked) = exec.referenced_resources().find(|r| r.revoked) {
        return Some(format!(
            "Blocked by revoked {:?} {}",
            revoked.kind, revoked.id
        ));
    }
    if let Some(OperationAuthorizationDecision::Ask(ask)) =
        exec.resource_ask(&grant.resource_grants)
    {
        return Some(
            ask.reason
                .unwrap_or_else(|| "Missing resource authorization".to_owned()),
        );
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AgentApprovalStore;
    use cloud_terrastodon_execution::CallerPrincipal;
    use cloud_terrastodon_execution::ExecutionOrigin;
    use cloud_terrastodon_execution::ExpressionSurface;
    use cloud_terrastodon_execution::OperationAuthorizationDecisionRequest;
    use cloud_terrastodon_execution::OperationAuthorizationScopeContext;
    use cloud_terrastodon_execution::ResourceCapabilityRight;
    use cloud_terrastodon_execution::ResourceDescriptor;
    use cloud_terrastodon_execution::ResourceKind;
    use cloud_terrastodon_registry::Effect;
    use cloud_terrastodon_registry::TransitiveActionSubspaceSnapshot;
    use std::collections::BTreeMap;
    use teamy_cancellation::CancellationToken;

    #[tokio::test]
    async fn preview_reports_missing_resource_grant_for_bare_permit_on_cross_cell_stream()
    -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = AgentApprovalStore::new(dir.path().into());
        let profile = CommandProfileId::new("default")?;
        let rule_id: AgentRuleId = "permit-human-read".parse()?;
        let rule = store.propose_rule(
            &profile,
            Some(&rule_id),
            "if { $request | is Execution } { if { $request.origin | is ExecutionOrigin::User } { if { $request.read_only() | is true } { permit } } }".parse()?,
            None,
        )?;
        store.review_profile_rule(&profile, &rule.id, 1, true)?;
        let policy = store.load()?;

        let owner = CallerPrincipal::NotebookCell {
            notebook_id: "nb-1".to_owned(),
            cell_id: "cell-1".to_owned(),
            origin: ExecutionOrigin::User,
            chat_id: None,
        };
        let caller_other_cell = CallerPrincipal::NotebookCell {
            notebook_id: "nb-1".to_owned(),
            cell_id: "cell-2".to_owned(),
            origin: ExecutionOrigin::User,
            chat_id: None,
        };
        let resource = ResourceDescriptor {
            kind: ResourceKind::LiveStreamHandle,
            id: "stream-1".to_owned(),
            owner: owner.clone(),
            live_handle_id: None,
            generation: 0,
            rights: vec![
                ResourceCapabilityRight::Read,
                ResourceCapabilityRight::Subscribe,
            ],
            required_rights: vec![
                ResourceCapabilityRight::Read,
                ResourceCapabilityRight::Subscribe,
            ],
            revoked: false,
            label: Some("teamy-transcriber listen".to_owned()),
        };

        let mut cross_cell = OperationAuthorizationDecisionRequest {
            caller: Some(caller_other_cell),
            argument_provenance: BTreeMap::new(),
            pipeline_input: None,
            resources: vec![resource.clone()],
            operation: "cloud_terrastodon_shell::MapCommand".to_owned(),
            argument_shapes: Vec::new(),
            canonical_arguments: None,
            presented_arguments: None,
            subspace_snapshot: Some(TransitiveActionSubspaceSnapshot {
                operation: "cloud_terrastodon_shell::MapCommand".to_owned(),
                subspace: "test".to_owned(),
                direct_effects: vec![Effect::Read],
                children: Vec::new(),
            }),
            origin: ExecutionOrigin::User,
            scope_context: OperationAuthorizationScopeContext {
                surface: Some(ExpressionSurface::NotebookCell),
                notebook_id: Some("nb-1".to_owned()),
                cell_id: Some("cell-2".to_owned()),
                ..Default::default()
            },
            parent_permit: None,
        };

        let token = CancellationToken::new();
        let rows = token
            .with_async_scope(|scope| {
                let policy = policy.clone();
                let profile = profile.clone();
                let request = AuthorizationDecisionRequest::execution(cross_cell.clone());
                async move {
                    policy
                        .preview_rules(&profile, &request, Timestamp::UNIX_EPOCH, &scope)
                        .await
                }
            })
            .await?;
        let matched = rows
            .iter()
            .find(|r| r.id == rule.id)
            .expect("permit-human-read preview row");
        assert_eq!(matched.verdict, Some(RuleVerdict::Permit));
        assert_eq!(
            matched.limitation.as_deref(),
            Some("Missing authorization for LiveStreamHandle stream-1")
        );

        // When the same cell owns the resource, no limitation is reported.
        cross_cell.caller = Some(owner);
        cross_cell.scope_context.cell_id = Some("cell-1".to_owned());
        let owned_rows = token
            .with_async_scope(|scope| {
                let policy = policy.clone();
                let profile = profile.clone();
                let request = AuthorizationDecisionRequest::execution(cross_cell);
                async move {
                    policy
                        .preview_rules(&profile, &request, Timestamp::UNIX_EPOCH, &scope)
                        .await
                }
            })
            .await?;
        let owned_match = owned_rows
            .iter()
            .find(|r| r.id == rule.id)
            .expect("permit-human-read preview row");
        assert_eq!(owned_match.verdict, Some(RuleVerdict::Permit));
        assert_eq!(owned_match.limitation, None);
        Ok(())
    }
}
