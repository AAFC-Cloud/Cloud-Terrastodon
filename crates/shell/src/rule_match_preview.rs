use crate::AgentApprovalPolicy;
use crate::AgentRuleId;
use crate::AgentRuleState;
use crate::CommandProfileId;
use crate::RulePhase;
use crate::RuleTarget;
use crate::RuleVerdict;
use crate::ShellRuleEngine;
use crate::ShellRuleExpression;
use cloud_terrastodon_execution::OperationAuthorizationDecisionRequest;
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
    pub target: RuleTarget,
    /// None means the expression could not be evaluated. Abstain means
    /// the expression ran and did not make a decision.
    pub verdict: Option<RuleVerdict>,
}

impl RuleMatchPreview {
    pub fn matches(&self, phase: RulePhase) -> bool {
        self.target.includes(phase) && self.verdict.is_some_and(|v| v != RuleVerdict::Abstain)
    }
}

impl AgentApprovalPolicy {
    /// Inspect the entire profile without applying precedence, publishing
    /// decisions, recording history or inspecting/consuming saved permits.
    /// Only enabled execution rules can affect the chat baseline. A proposal
    /// must never make another rule appear to have granted access.
    pub async fn preview_rules(
        &self,
        profile: &CommandProfileId,
        request: &OperationAuthorizationDecisionRequest,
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
                    let target = revision.definition.target();
                    let mut verdict = None;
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
                        if revision.state == AgentRuleState::Enabled
                            && target.includes(RulePhase::Admission)
                        {
                            chat_access |= granted;
                        }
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
                        target,
                        verdict,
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
        request: &OperationAuthorizationDecisionRequest,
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
