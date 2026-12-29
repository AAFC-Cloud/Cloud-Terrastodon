use crate::AgentApprovalRule as Rule;
use crate::AgentApprovalStore;
use crate::AgentChatThreadId;
use crate::CommandProfileId;
use crate::CommandProfilePolicy;
use crate::DisclosureRuleScope;
use crate::PermitCommand;
use crate::RuleDecisionScopeArg;
use crate::ShellRuleExpression;
use crate::agent_chat::ChatCallId;
use crate::agent_chat::ChatReviewChoice;
use crate::agent_chat::ChatState;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CallerPrincipal;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::DenyContinuationMode;
use cloud_terrastodon_execution::DenyResponseDraft;
use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_execution::OperationAuthorizationArgumentMatch as Arguments;
use cloud_terrastodon_execution::OperationAuthorizationDecision as Decision;
use cloud_terrastodon_execution::OperationAuthorizationDecisionLog;
use cloud_terrastodon_execution::OperationAuthorizationPolicy;
use cloud_terrastodon_execution::OperationAuthorizationScope as Scope;
use cloud_terrastodon_execution::OutputDisclosureChoice as Output;
use cloud_terrastodon_execution::ReviewResponseDraft;
use cloud_terrastodon_execution::validate_review_authority;
use eyre::Result;
use eyre::WrapErr;
use eyre::bail;
use eyre::ensure;
use eyre::eyre;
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
    /// Save a denial for this one-based pipeline stage. Human reviewers only.
    #[facet(figue::named)]
    pub save_deny_stage: Option<usize>,
    /// Match this canonical argument in future agent calls. Repeat to require multiple matches.
    #[facet(figue::named, default)]
    pub match_argument: Vec<String>,
    /// Additional alternative group of comma-separated arguments for a saved denial. Repeat for more groups.
    #[facet(figue::named, default)]
    pub or_match_argument: Vec<String>,
    /// Absolute expiry of the saved rule. The current response is unaffected.
    #[facet(figue::named)]
    pub rule_until: Option<Timestamp>,
    /// Include the full denial rule in this single human-approved model reply.
    #[facet(figue::named, default)]
    pub include_denial_rule: bool,
    /// For an operation disclosure rule, require exact arguments or select comma-separated field paths.
    #[facet(figue::named)]
    pub disclosure_arguments: Option<String>,
    /// Apply the saved denial across commands with the same selected argument values.
    #[facet(figue::named, default)]
    pub all_commands: bool,
    /// Save an enabled disclosure rule for future results matching this scope. Human reviewers only.
    #[facet(figue::named)]
    pub save_disclosure_rule: Option<DisclosureRuleScope>,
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
        ensure!(
            !self.include_denial_rule
                || (self.decision == "permit"
                    && matches!(chat.status.state, ChatState::AwaitingDisclosure { .. })
                    && call.denial_with_rule(&chat.policy(rules)?).is_some()),
            "Only a pending denial with source can share the rule"
        );
        let now = Timestamp::now();
        let mut submission =
            crate::ReviewSubmission::chat(self.chat_id, call.id, self.revision, reviewer.clone())
                .in_profile(chat.policy(rules)?.active_profile_id().clone());
        ensure!(
            self.rule_until.is_none()
                || self.save_deny_stage.is_some()
                || self.save_disclosure_rule.is_some(),
            "--rule-until requires a saved rule"
        );
        ensure!(
            self.disclosure_arguments.is_none() || self.save_disclosure_rule.is_some(),
            "--disclosure-arguments requires a disclosure rule"
        );
        ensure!(
            self.or_match_argument.is_empty() || self.save_deny_stage.is_some(),
            "--or-match-argument requires a saved denial"
        );
        let saved_denial = if let Some(stage) = self.save_deny_stage {
            ensure!(
                reviewer == &CallerPrincipal::Human,
                "Only humans can save denial rules"
            );
            ensure!(
                self.decision == "deny"
                    && matches!(chat.status.state, ChatState::AwaitingApproval { .. }),
                "Saving a denial requires an execution denial"
            );
            let index = stage
                .checked_sub(1)
                .ok_or_else(|| eyre!("Stage numbers start at 1"))?;
            let item = call
                .stages
                .get(index)
                .ok_or_else(|| eyre!("Unknown stage"))?
                .restored();
            ensure!(
                index >= call.binding.as_ref().map_or(0, |b| b.index)
                    && item.stage.will_execute
                    && !item.stage.needs_pipeline_input
                    && item.evaluation.effective_rule == Rule::Ask,
                "Choose a stage awaiting approval"
            );
            let mut groups = vec![self.match_argument.clone()];
            groups.extend(
                self.or_match_argument
                    .iter()
                    .map(|group| group.split(',').map(str::to_owned).collect()),
            );
            Some(ShellRuleExpression::for_agent_denial_groups(
                &item
                    .stage
                    .to_decision_request(ExecutionOrigin::Agent, context.clone()),
                &groups,
                self.all_commands,
                self.rule_until,
                self.reason.as_deref(),
            )?)
        } else {
            ensure!(
                (self.match_argument.is_empty()
                    || (self.decision == "permit"
                        && self.argument_match.as_deref() == Some("fields")))
                    && !self.all_commands,
                "Argument denial requires --save-deny-stage"
            );
            None
        };
        if let Some(scope) = self.save_disclosure_rule {
            ensure!(
                reviewer == &CallerPrincipal::Human,
                "Only humans can save disclosure rules"
            );
            ensure!(
                matches!(chat.status.state, ChatState::AwaitingDisclosure { .. }),
                "Saving a disclosure rule requires a pending disclosure review"
            );
            let share = match self.decision.as_str() {
                "permit" => true,
                "deny" => false,
                _ => {
                    bail!("Expected permit or deny");
                }
            };
            let requests: Vec<_> = chat
                .disclosure_requests(call)
                .into_iter()
                .map(|(request, _)| request)
                .collect();
            let fields = self.disclosure_arguments.map(|text| {
                if text == "exact" {
                    vec![]
                } else {
                    text.split(',').map(str::to_owned).collect()
                }
            });
            let expression = scope.expression_with_terms(
                &requests,
                share,
                self.reason.as_deref(),
                self.rule_until,
                fields.as_deref(),
            )?;
            submission.save_rule(expression)?;
        }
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
                if matches!(chat.status.state, ChatState::AwaitingDisclosure { .. })
                    || call.stages.is_empty()
                {
                    ChatReviewChoice::Deny {
                        reason: Some(denial.reason),
                        stop: denial.continuation == DenyContinuationMode::Stop,
                    }
                } else {
                    for (index, stage) in call.stages.iter().enumerate() {
                        let req = stage
                            .restored()
                            .stage
                            .to_decision_request(ExecutionOrigin::Agent, context.clone());
                        submission.answer(
                            index,
                            &req,
                            ReviewResponseDraft::Deny(denial.clone()),
                            vec![],
                            saved_denial
                                .clone()
                                .filter(|_| self.save_deny_stage == Some(index + 1)),
                        )?;
                    }
                    submission.choice(Rule::Deny)?
                }
            }
            "permit" => {
                let human = matches!(reviewer, CallerPrincipal::Human);
                submission.authorize_delegation(executor, self.delegatable)?;
                let supervisor = if human {
                    None
                } else {
                    let profile = if let Some(chat_id) = reviewer.chat_id() {
                        let supervisor_id = chat_id
                            .parse::<AgentChatThreadId>()
                            .wrap_err("Invalid supervisor chat ID")?;
                        let supervisor_chat = store
                            .snapshot(supervisor_id)
                            .wrap_err("Reading supervisor chat")?;
                        supervisor_chat.status.profile
                    } else {
                        CommandProfileId::default()
                    };
                    Some(CommandProfilePolicy::for_agent(
                        &profile,
                        &rules.load()?,
                        log.for_job(executor.cancellation()),
                    )?)
                };
                ensure!(
                    human || !matches!(chat.status.state, ChatState::AwaitingDisclosure { .. }),
                    "Only a human may release output"
                );
                ensure!(
                    self.reason.is_none() && self.continuation.is_none(),
                    "Denial flags cannot accompany permission"
                );
                let policy = chat.policy(rules)?;
                let output = chat.disclosure_rule(&policy, call)?;
                if matches!(chat.status.state, ChatState::AwaitingDisclosure { .. }) {
                    ensure!(output != Rule::Deny, "Output sharing denied");
                    if self.include_denial_rule {
                        ChatReviewChoice::ShareDenialRule
                    } else {
                        ChatReviewChoice::Share
                    }
                } else {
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
                        if stage.evaluation.effective_rule == Rule::Allow {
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
                        if matches!(draft.scope, Scope::ToolCall(_)) {
                            draft.scope = Scope::one_call(&req)?;
                        }
                        let once =
                            matches!(draft.scope, Scope::ToolCall(_) | Scope::Attempt { .. });
                        ensure!(once || human, "Only single-call review is authorized");
                        draft.max_uses = self.max_uses.or(once.then_some(1));
                        draft.grant_timespan = self
                            .grant_timespan
                            .as_deref()
                            .map(PermitCommand::parse_timespan)
                            .transpose()?;
                        draft.note = self.note.clone();
                        match self.argument_match.as_deref() {
                            None | Some("structurally-equivalent" | "exact") => {}
                            Some("fields") if human && !once => {
                                draft.argument_match =
                                    Arguments::selected_fields(&req, &self.match_argument)?;
                            }
                            Some("any" | "any-arguments") if human => {
                                draft.argument_match = Arguments::AnyArguments
                            }
                            _ => {
                                bail!("Unsupported argument match");
                            }
                        }
                        ensure!(
                            human
                                || self.output_disclosure != Some(Output::ShareAutomatically)
                                || (draft.output_disclosure == Output::ShareAutomatically
                                    && output == Rule::Allow),
                            "Only a human may release hidden output"
                        );
                        draft.output_disclosure = self.output_disclosure.unwrap_or(
                            if human && output == Rule::Allow && !req.has_hidden_inputs() {
                                Output::ShareAutomatically
                            } else {
                                draft.output_disclosure
                            },
                        );
                        for grant in &mut draft.resource_grants {
                            grant.delegatable = self.delegatable;
                        }
                        let mut authority = vec![];
                        if let Some(supervisor) = &supervisor {
                            let mut parent = req.clone();
                            parent.scope_context = executor.scope_context().clone();
                            parent.caller = Some(reviewer.clone());
                            parent.origin = reviewer.origin();
                            // A non-consuming profile decision and an explicit
                            // delegatable grant are both necessary. The journal
                            // debits the grant only when the review commits.
                            match futures::executor::block_on(supervisor.preview(&parent))? {
                                Decision::Permit(_) => {}
                                Decision::Deny(denial) => {
                                    bail!("Supervisor denied: {}", denial.format_diagnostic());
                                }
                                Decision::Ask(ask) => {
                                    bail!(
                                        "Supervisor requires approval: {}",
                                        ask.format_diagnostic(&parent.operation)
                                    );
                                }
                                Decision::Abstain => {
                                    bail!("Supervisor has no authority");
                                }
                            }
                            let Decision::Permit(parent) = log.inspect_at(&parent, now)? else {
                                bail!("Missing active supervisor grant");
                            };
                            ensure!(parent.delegatable, "Supervisor grant cannot be delegated");
                            authority = parent.resource_grants;
                        }
                        submission.answer(
                            index,
                            &req,
                            ReviewResponseDraft::Permit(draft),
                            authority,
                            None,
                        )?;
                    }
                    submission.choice(output)?
                }
            }
            _ => {
                bail!("Expected permit or deny");
            }
        };
        let updated = store.submit_review_as(
            self.chat_id,
            self.call_id,
            self.revision,
            choice,
            reviewer,
            || submission.submit(&log, Some(rules)),
        )?;
        Ok(CliOutput::facet(updated.status))
    }
}
cloud_terrastodon_registry::register_thing!(ReviewRespondArgs);
cloud_terrastodon_registry::register_agent_command!(ReviewRespondArgs, effects = [Write]);
