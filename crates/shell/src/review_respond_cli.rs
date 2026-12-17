use crate::agent_chat::{ChatCallId, ChatReviewChoice, ChatState};
use crate::{
    AgentApprovalRule as Rule, AgentApprovalStore, AgentApprovalTarget, AgentChatThreadId,
    PermitCommand, RuleDecisionScopeArg,
};
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::{
    CallerPrincipal, CloudTerrastodonExecutor, DenyContinuationMode, DenyResponseDraft,
    ExecutionOrigin, OperationAuthorizationArgumentMatch as Arguments,
    OperationAuthorizationDecisionLog, OperationAuthorizationDecisionResponse as Response,
    OperationAuthorizationScope as Scope, OutputDisclosureChoice as Output, PermitResponseDraft,
    ReviewResponseDraft, validate_review_authority,
};
use eyre::{Result, bail, ensure, eyre};
use facet::Facet;
use jiff::Timestamp;
/// Publish a decision for one pending call at its exact review revision.
#[derive(Facet)]
pub struct ReviewRespondArgs {
    #[facet(figue::positional)]
    pub chat_id: AgentChatThreadId,
    #[facet(figue::positional)]
    pub call_id: ChatCallId,
    #[facet(figue::named)]
    pub revision: u64,
    #[facet(figue::named)]
    pub decision: String,
    #[facet(figue::named)]
    pub scope: Option<RuleDecisionScopeArg>,
    #[facet(figue::named)]
    pub argument_match: Option<String>,
    #[facet(figue::named)]
    pub max_uses: Option<u64>,
    #[facet(figue::named)]
    pub grant_timespan: Option<String>,
    #[facet(figue::named)]
    pub output_disclosure: Option<Output>,
    #[facet(figue::named)]
    pub note: Option<String>,
    #[facet(figue::named, default)]
    pub delegatable: bool,
    #[facet(figue::named)]
    pub reason: Option<String>,
    #[facet(figue::named)]
    pub continuation: Option<DenyContinuationMode>,
}
impl ReviewRespondArgs {
    pub(crate) fn invoke(
        self,
        executor: &CloudTerrastodonExecutor,
        rules: &AgentApprovalStore,
    ) -> Result<CliOutput> {
        let reviewer = executor.caller();
        let target = CallerPrincipal::AgentChat {
            chat_id: self.chat_id.to_string(),
        };
        validate_review_authority(reviewer, &target, &[], &[]).map_err(eyre::Report::msg)?;
        let store = rules.chats();
        let chat = store.snapshot(self.chat_id)?;
        let call = chat
            .calls
            .iter()
            .find(|c| c.id == self.call_id)
            .ok_or_else(|| eyre!("Unknown call"))?;
        let context = chat.review_scope(call.id);
        let log = OperationAuthorizationDecisionLog::open_shared(rules.decision_log_path())?;
        let now = Timestamp::now();
        let mut records = vec![];
        let choice = match self.decision.as_str() {
            "deny" => {
                ensure!(
                    self.scope.is_none()
                        && self.argument_match.is_none()
                        && self.max_uses.is_none()
                        && self.grant_timespan.is_none()
                        && self.output_disclosure.is_none()
                        && self.note.is_none()
                        && !self.delegatable,
                    "Permit flags cannot accompany denial"
                );
                let denial = DenyResponseDraft {
                    reason: self.reason.unwrap_or_default(),
                    scope: Scope::ToolCall(call.id.to_string()),
                    continuation: self.continuation.unwrap_or_default(),
                };
                for stage in &call.stages {
                    let req = stage
                        .restored()
                        .stage
                        .to_decision_request(ExecutionOrigin::Agent, context.clone());
                    records.push((
                        req.clone(),
                        Response::Deny(denial.into_deny_details(&req, now)),
                        vec![],
                    ));
                }
                ChatReviewChoice::Deny {
                    reason: Some(denial.reason),
                    stop: denial.continuation == DenyContinuationMode::Stop,
                }
            }
            "permit" => {
                ensure!(
                    self.reason.is_none() && self.continuation.is_none(),
                    "Denial flags cannot accompany permission"
                );
                let policy = chat.policy(rules)?;
                let output = policy.rule(&AgentApprovalTarget::ToolResult);
                if matches!(chat.status.state, ChatState::AwaitingDisclosure { .. }) {
                    ensure!(output != Rule::Deny, "Output sharing denied");
                    ChatReviewChoice::Share
                } else {
                    let mut sharing = Rule::Allow;
                    let mut granted = vec![];
                    let parents = log.active_permits_for_origin_and_scope(
                        reviewer.origin(),
                        executor.scope_context(),
                        now,
                    )?;
                    for (index, stage) in call
                        .stages
                        .iter()
                        .enumerate()
                        .skip(call.binding.as_ref().map_or(0, |b| b.index))
                    {
                        let stage = stage.restored();
                        if !stage.stage.will_execute || stage.stage.needs_pipeline_input {
                            continue;
                        }
                        ensure!(
                            stage.evaluation.effective_rule != Rule::Deny,
                            "Stage denied"
                        );
                        if stage.evaluation.effective_rule == Rule::Allow
                            && policy.rule(&AgentApprovalTarget::ShellTool) != Rule::Ask
                        {
                            continue;
                        }
                        let req = stage
                            .stage
                            .to_decision_request(ExecutionOrigin::Agent, context.clone());
                        let ReviewResponseDraft::Permit(mut draft) =
                            ReviewResponseDraft::allow_once(&req)?
                        else {
                            bail!("Missing permit");
                        };
                        if let Some(scope) = self.scope {
                            draft.scope = scope.resolve(&context)?;
                        }
                        let once = matches!(draft.scope, Scope::ToolCall(_));
                        ensure!(
                            once || (!policy.settings.force_approval && reviewer.is_human()),
                            "Only single-call review is authorized"
                        );
                        draft.max_uses = self.max_uses.or(once.then_some(1));
                        draft.grant_timespan = self
                            .grant_timespan
                            .as_deref()
                            .map(PermitCommand::parse_timespan)
                            .transpose()?;
                        draft.note = self.note.clone();
                        match self.argument_match.as_deref() {
                            None | Some("structurally-equivalent" | "exact") => {}
                            Some("any" | "any-arguments") if reviewer.is_human() => {
                                draft.argument_match = Arguments::AnyArguments
                            }
                            _ => {
                                bail!("Unsupported argument match");
                            }
                        }
                        draft.output_disclosure =
                            self.output_disclosure.unwrap_or(draft.output_disclosure);
                        sharing = match (sharing, draft.output_disclosure) {
                            (Rule::Deny, _) | (_, Output::KeepHiddenFromModel) => Rule::Deny,
                            (Rule::Ask, _) | (_, Output::ReviewOutputFirst) => Rule::Ask,
                            _ => Rule::Allow,
                        };
                        for grant in &mut draft.resource_grants {
                            grant.delegatable = self.delegatable;
                        }
                        let mut parent_request = req.clone();
                        parent_request.scope_context = executor.scope_context().clone();
                        parent_request.caller = Some(reviewer.clone());
                        let authority: Vec<_> = parents
                            .iter()
                            .filter(|(p, _)| {
                                p.matches_identity(&parent_request)
                                    && p.covers_snapshot(&stage.stage.subspace_snapshot()).is_ok()
                            })
                            .flat_map(|(p, _)| p.resource_grants.iter().cloned())
                            .collect();
                        validate_review_authority(
                            reviewer,
                            &target,
                            &draft.resource_grants,
                            &authority,
                        )
                        .map_err(eyre::Report::msg)?;
                        let mut permit = draft.into_permit_details(&req, now)?;
                        permit.review_tx_id = Some(PermitResponseDraft::transaction_id(
                            &self.chat_id.to_string(),
                            &call.id.to_string(),
                            self.revision,
                            index,
                        ));
                        records.push((req, Response::permit(permit), authority));
                        granted.push(index);
                    }
                    ensure!(!granted.is_empty(), "No reviewable stage");
                    if output == Rule::Deny {
                        sharing = Rule::Deny;
                    }
                    ChatReviewChoice::Run {
                        granted,
                        sharing,
                        deferred: vec![],
                    }
                }
            }
            _ => {
                bail!("Expected permit or deny");
            }
        };
        let updated =
            store.submit_review(self.chat_id, self.call_id, self.revision, choice, || {
                for (req, response, authority) in records {
                    log.record_reviewed_decision(&req, response, reviewer, &authority)?;
                }
                Ok(())
            })?;
        Ok(CliOutput::facet(updated.status))
    }
}
cloud_terrastodon_registry::register_thing!(ReviewRespondArgs);
cloud_terrastodon_registry::register_agent_command!(ReviewRespondArgs,ask_by_default: true, effects = [Write]);
