use crate::AgentApprovalRule as Rule;
use crate::AgentApprovalStore;
use crate::AgentChatThreadId;
use crate::ShellRuleExpression;
use crate::agent_chat::ChatCallId;
use crate::agent_chat::ChatReviewChoice;
use cloud_terrastodon_execution::CallerPrincipal;
use cloud_terrastodon_execution::DenyContinuationMode;
use cloud_terrastodon_execution::OperationAuthorizationDecisionLog as Log;
use cloud_terrastodon_execution::OperationAuthorizationDecisionRequest as Request;
use cloud_terrastodon_execution::OperationAuthorizationDecisionResponse as Response;
use cloud_terrastodon_execution::OperationAuthorizationDenyDetails;
use cloud_terrastodon_execution::OperationAuthorizationScope as Scope;
use cloud_terrastodon_execution::OutputDisclosureChoice;
use cloud_terrastodon_execution::PermitResponseDraft;
use cloud_terrastodon_execution::ResourceCapabilityGrant;
use cloud_terrastodon_execution::ReviewResponseDraft;
use cloud_terrastodon_execution::validate_review_authority;
use eyre::Result;
use eyre::ensure;
use jiff::Timestamp;
use uuid::Uuid;

/// One host-authenticated response to a waiting review. Nothing is published
/// until every draft has been checked. The enclosing chat journal holds its
/// revision lock during publication. A notebook owns its waiting sender.
pub struct ReviewSubmission {
    transaction: Uuid,
    reviewer: CallerPrincipal,
    records: Vec<(Request, Response, Vec<ResourceCapabilityGrant>)>,
    denial: Option<(OperationAuthorizationDenyDetails, DenyContinuationMode)>,
    edits: Vec<ShellRuleExpression>,
    profile: crate::CommandProfileId,
    granted: Vec<(usize, cloud_terrastodon_execution::ExecutionOrigin)>,
    supervisor_scope: Option<cloud_terrastodon_execution::OperationAuthorizationScopeContext>,
    delegatable: bool,
    sharing: Option<Rule>,
    chat: Option<(AgentChatThreadId, ChatCallId, u64)>,
}

impl ReviewSubmission {
    pub fn chat(
        chat: AgentChatThreadId,
        call: ChatCallId,
        revision: u64,
        reviewer: CallerPrincipal,
    ) -> Self {
        Self {
            transaction: PermitResponseDraft::transaction_id(
                &chat.to_string(),
                &call.to_string(),
                revision,
                usize::MAX,
            ),
            reviewer,
            chat: Some((chat, call, revision)),
            ..Self::notebook()
        }
    }

    pub fn notebook() -> Self {
        Self {
            transaction: Uuid::new_v4(),
            reviewer: CallerPrincipal::Human,
            records: vec![],
            denial: None,
            edits: vec![],
            profile: crate::CommandProfileId::default(),
            granted: vec![],
            supervisor_scope: None,
            delegatable: false,
            sharing: None,
            chat: None,
        }
    }

    /// Scope future rule edits to the profile displayed during review.
    pub fn in_profile(mut self, profile: crate::CommandProfileId) -> Self {
        self.profile = profile;
        self
    }

    pub fn profile(&self) -> &crate::CommandProfileId {
        &self.profile
    }

    /// A retry of the same pending notebook dialog has the same identity.
    pub fn retry(&self) -> Self {
        Self {
            transaction: self.transaction,
            reviewer: self.reviewer.clone(),
            chat: self.chat,
            profile: self.profile.clone(),
            ..Self::notebook()
        }
    }
    pub(crate) fn authorize_delegation(
        &mut self,
        executor: &cloud_terrastodon_execution::CloudTerrastodonExecutor,
        delegatable: bool,
    ) -> Result<()> {
        ensure!(
            executor.caller() == &self.reviewer,
            "Reviewer identity changed"
        );
        self.supervisor_scope = Some(executor.scope_context().clone());
        self.delegatable = delegatable;
        Ok(())
    }
    pub fn answer(
        &mut self,
        index: usize,
        request: &Request,
        draft: ReviewResponseDraft,
        authority: Vec<ResourceCapabilityGrant>,
        edit: Option<ShellRuleExpression>,
    ) -> Result<()> {
        ensure!(
            edit.is_none() || matches!(self.reviewer, CallerPrincipal::Human),
            "No authority to edit policy"
        );
        let now = Timestamp::now();
        let response = match draft {
            ReviewResponseDraft::Deny(mut denial) => {
                validate_review_authority(
                    &self.reviewer,
                    &request.effective_caller(),
                    &[],
                    &authority,
                )
                .map_err(eyre::Report::msg)?;
                denial.scope = Scope::one_call(request)?;
                let details = denial.into_deny_details(request, now);
                if self.denial.is_none() || denial.continuation == DenyContinuationMode::Stop {
                    self.denial = Some((details.clone(), denial.continuation));
                }
                Response::Deny(details)
            }
            ReviewResponseDraft::Permit(draft) => {
                ensure!(
                    edit.is_none(),
                    "Submit a policy edit independently of an invocation permit"
                );
                self.grant(
                    index,
                    request,
                    draft.into_permit_details(request, now)?,
                    authority,
                )?;
                self.sharing = Some(
                    match (self.sharing.unwrap_or(Rule::Allow), draft.output_disclosure) {
                        (Rule::Deny, _) | (_, OutputDisclosureChoice::KeepHiddenFromModel) => {
                            Rule::Deny
                        }
                        (Rule::Ask, _) | (_, OutputDisclosureChoice::ReviewOutputFirst) => {
                            Rule::Ask
                        }
                        _ => Rule::Allow,
                    },
                );
                return Ok(());
            }
        };
        self.edits.extend(edit);
        self.records.push((request.clone(), response, authority));
        Ok(())
    }

    /// Attach a grant to the reviewed stage, including promotions after execution.
    pub fn grant(
        &mut self,
        index: usize,
        request: &Request,
        mut permit: cloud_terrastodon_execution::OperationAuthorizationPermitDetails,
        authority: Vec<ResourceCapabilityGrant>,
    ) -> Result<()> {
        permit.delegatable |= self.delegatable;
        validate_review_authority(
            &self.reviewer,
            &request.effective_caller(),
            &permit.resource_grants,
            &authority,
        )
        .map_err(eyre::Report::msg)?;
        ensure!(
            permit.matches_identity(request),
            "Permit does not cover the reviewed request"
        );
        ensure!(
            !self.granted.contains(&(index, request.origin)),
            "Duplicate answer for stage"
        );
        if let Some(snapshot) = &request.subspace_snapshot {
            permit
                .covers_snapshot(snapshot)
                .map_err(eyre::Report::msg)?;
        }
        permit.review_tx_id = self.chat.map(|(chat, call, revision)| {
            PermitResponseDraft::transaction_id(
                &chat.to_string(),
                &call.to_string(),
                revision,
                index,
            )
        });
        self.granted.push((index, request.origin));
        self.records
            .push((request.clone(), Response::permit(permit), authority));
        Ok(())
    }

    pub fn save_rule(&mut self, expression: ShellRuleExpression) -> Result<()> {
        ensure!(
            matches!(self.reviewer, CallerPrincipal::Human),
            "No authority to edit policy"
        );
        self.edits.push(expression);
        Ok(())
    }

    pub fn denial(&self) -> Option<(OperationAuthorizationDenyDetails, DenyContinuationMode)> {
        self.denial.clone()
    }

    pub fn choice(&self, output: Rule) -> Result<ChatReviewChoice> {
        if let Some((details, mode)) = &self.denial {
            return Ok(ChatReviewChoice::Deny {
                reason: Some(details.reason.clone()),
                stop: *mode == DenyContinuationMode::Stop,
            });
        }
        ensure!(!self.granted.is_empty(), "No reviewable stage");
        Ok(ChatReviewChoice::Run {
            granted: self.granted.iter().map(|(index, _)| *index).collect(),
            sharing: if output == Rule::Deny {
                Rule::Deny
            } else {
                self.sharing.unwrap_or(Rule::Ask)
            },
            deferred: vec![],
        })
    }

    /// Only the host publishes the resulting continuation, after this succeeds.
    pub fn submit(self, log: &Log, rules: Option<&AgentApprovalStore>) -> Result<()> {
        let journal = || {
            log.record_review_with_scope(
                self.transaction,
                &self.reviewer,
                self.records,
                self.supervisor_scope.as_ref(),
            )
        };
        if self.edits.is_empty() {
            return journal();
        }
        rules
            .ok_or_else(|| eyre::eyre!("Missing agent rule store"))?
            .publish_review_rules(&self.profile, self.edits, journal)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_execution::DenyResponseDraft;
    use cloud_terrastodon_execution::ExecutionOrigin;
    use cloud_terrastodon_execution::OperationAuthorizationDecision as Decision;
    use std::io::Write;

    fn request() -> Result<Request> {
        let stage = "echo hello"
            .parse::<crate::CloudTerrastodonShellExpression>()?
            .review_stages(None)?
            .remove(0);
        let mut request = stage.to_decision_request(ExecutionOrigin::Agent, Default::default());
        request.scope_context.attempt_id = Some(Uuid::new_v4());
        Ok(request)
    }

    #[test]
    fn rejects_invalid_budgets_and_unbounded_single_invocations() -> Result<()> {
        let ReviewResponseDraft::Permit(mut draft) = ReviewResponseDraft::allow_once(&request()?)?
        else {
            panic!()
        };
        draft.scope = Scope::Global;
        for span in ["-PT1H", "PT0S"] {
            draft.grant_timespan = Some(span.parse()?);
            assert!(draft.validate().is_err());
        }
        draft.grant_timespan = None;
        draft.execution_timeout = Some(std::time::Duration::ZERO);
        assert!(draft.validate().is_err());
        draft.execution_timeout = None;
        draft.max_uses = None;
        for scope in [
            Scope::ToolCall("t".into()),
            Scope::CellRun {
                notebook_id: "n".into(),
                cell_id: "c".into(),
                run_id: "r".into(),
                origin: ExecutionOrigin::User,
            },
        ] {
            draft.scope = scope;
            assert!(draft.validate().is_err());
        }
        Ok(())
    }
    #[test]
    fn nested_fields_mean_the_same_in_the_editor_and_the_evaluator() -> Result<()> {
        use cloud_terrastodon_execution::CanonicalOperationArguments;
        use cloud_terrastodon_execution::OperationAuthorizationArgumentMatch;
        use cloud_terrastodon_execution::OperationAuthorizationPolicy;
        use facet_value::value;
        let temp = tempfile::tempdir()?;
        let store = AgentApprovalStore::new(temp.path().into());
        let mut first = request()?;
        first.canonical_arguments = Some(CanonicalOperationArguments::new(
            value!({"target":{"tenant":"test","account":"first"}}),
        ));
        let mut second = first.clone();
        second.canonical_arguments = Some(CanonicalOperationArguments::new(
            value!({"target":{"tenant":"test","account":"second"}}),
        ));
        let mut other = second.clone();
        other.canonical_arguments = Some(CanonicalOperationArguments::new(
            value!({"target":{"tenant":"other","account":"second"}}),
        ));
        let fields = ["target.tenant".into()];
        let matcher = OperationAuthorizationArgumentMatch::selected_fields(&first, &fields)?;
        assert!(matcher.matches(&second));
        assert!(!matcher.matches(&other));
        for outcome in [Rule::Allow, Rule::Ask, Rule::Deny] {
            let rule = ShellRuleExpression::for_agent_fields(&first, &fields, outcome, false)?;
            let engine = store
                .load()?
                .with_proposed_rule(rule)?
                .shell_rule_engine()?;
            let decision = futures::executor::block_on(engine.preview(&second))?;
            assert!(
                matches!(
                    (outcome, &decision),
                    (Rule::Allow, Decision::Permit(_))
                        | (Rule::Ask, Decision::Ask(_))
                        | (Rule::Deny, Decision::Deny(_))
                ),
                "{outcome:?} {decision:?}"
            );
            assert!(!matches!(
                futures::executor::block_on(engine.preview(&other))?,
                Decision::Deny(_) | Decision::Permit(_)
            ));
        }
        Ok(())
    }

    #[tokio::test]
    async fn previewing_and_saving_a_future_rule_leaves_the_completed_attempt_alone() -> Result<()>
    {
        use crate::AgentCommandPolicy;
        use crate::AgentShellStageEvaluation;
        use crate::CommandProfileId;
        use crate::SafetyRuleTestArgs;
        use cloud_terrastodon_execution::OperationAuthorizationPolicy;
        let temp = tempfile::tempdir()?;
        let store = AgentApprovalStore::new(temp.path().into());
        let log = Log::in_memory();
        let req = request()?;
        let mut submission = ReviewSubmission::notebook();
        submission.answer(
            0,
            &req,
            ReviewResponseDraft::allow_once(&req)?,
            vec![],
            None,
        )?;
        submission.submit(&log, None)?;
        let Decision::Permit(granted) = log.evaluate_at(&req, Timestamp::now())? else {
            panic!("missing attempt")
        };
        let old = log.history_for_operation(&req.operation)?;
        let agent =
            AgentCommandPolicy::new(CommandProfileId::default(), store.clone(), log.clone());
        let mut later = request()?;
        later.scope_context.attempt_id = Some(Uuid::new_v4());
        let mut expression = "echo hello".parse::<crate::CloudTerrastodonShellExpression>()?;
        let stage = expression.review_stages(None)?.remove(0);
        let deny = stage.exact_shell_rule(Rule::Deny)?;
        let before = store.load()?.rule_records().len();
        let from_cli = SafetyRuleTestArgs {
            profile: None,
            preview_rule: Some(deny.clone()),
            arguments: vec!["echo hello".into()],
        }
        .invoke_with_store(&store)?;
        let preview = &from_cli
            .peek_facet()
            .unwrap()
            .get::<Vec<AgentShellStageEvaluation>>()?[0]
            .evaluation;
        assert_eq!(preview.effective_rule, Rule::Deny);
        assert_eq!(
            preview.effective_rule,
            stage
                .evaluate(&store.load()?.with_proposed_rule(deny.clone())?)?
                .evaluation
                .effective_rule
        );
        assert_eq!(store.load()?.rule_records().len(), before);
        // The consumed one-call grant cannot authorize a different attempt.
        assert!(matches!(agent.preview(&later).await?, Decision::Ask(_)));
        let mut edit = ReviewSubmission::notebook();
        edit.save_rule(deny)?;
        edit.submit(&log, Some(&store))?;
        assert!(matches!(agent.preview(&later).await?, Decision::Deny(_)));
        assert_eq!(
            stage.evaluate(&store.load()?)?.evaluation.effective_rule,
            Rule::Deny
        );
        assert_eq!(log.history_for_operation(&req.operation)?, old);
        assert_eq!(log.usage_count(granted.permit_id)?, 1);
        Ok(())
    }

    #[test]
    fn stop_dominates_in_both_orders_and_denial_publishes_no_permits() -> Result<()> {
        use DenyContinuationMode::Continue;
        use DenyContinuationMode::Stop;
        for modes in [[Continue, Stop], [Stop, Continue]] {
            for mut batch in [
                ReviewSubmission::notebook(),
                ReviewSubmission::chat(
                    AgentChatThreadId::new(),
                    ChatCallId::default(),
                    2,
                    CallerPrincipal::Human,
                ),
            ] {
                let log = Log::in_memory();
                let permit = request()?;
                batch.answer(
                    0,
                    &permit,
                    ReviewResponseDraft::allow_once(&permit)?,
                    vec![],
                    None,
                )?;
                for (i, mode) in modes.into_iter().enumerate() {
                    let req = request()?;
                    let draft = DenyResponseDraft {
                        continuation: mode,
                        scope: Scope::one_call(&req)?,
                        reason: format!("{mode:?}"),
                    };
                    batch.answer(i + 1, &req, ReviewResponseDraft::Deny(draft), vec![], None)?;
                }
                assert!(matches!(
                    batch.choice(Rule::Allow)?,
                    ChatReviewChoice::Deny { stop: true, .. }
                ));
                assert_eq!(batch.denial().unwrap().1, Stop);
                batch.submit(&log, None)?;
                assert!(log.history_for_operation(&permit.operation)?.is_empty());
            }
        }
        Ok(())
    }

    #[test]
    fn one_answer_survives_duplicate_publication_and_interrupted_restart() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("audit.ndjson");
        let req = request()?;
        let chat = AgentChatThreadId::new();
        let call = ChatCallId::default();
        let submit = |log: &Log| -> Result<()> {
            let mut batch = ReviewSubmission::chat(chat, call, 1, CallerPrincipal::Human);
            batch.answer(
                0,
                &req,
                ReviewResponseDraft::allow_once(&req)?,
                vec![],
                None,
            )?;
            batch.submit(log, None)
        };
        let log = Log::open(file.clone())?;
        submit(&log)?;
        drop(log);
        std::fs::OpenOptions::new()
            .append(true)
            .open(&file)?
            .write_all(b"{\"partial\"")?;
        let log = Log::open(file.clone())?;
        submit(&log)?;
        assert_eq!(log.history_for_operation(&req.operation)?.len(), 1);
        assert!(matches!(
            log.evaluate_at(&req, Timestamp::now())?,
            Decision::Permit(_)
        ));
        drop(log);
        let log = Log::open(file)?;
        submit(&log)?;
        assert!(!matches!(
            log.evaluate_at(&req, Timestamp::now())?,
            Decision::Permit(_)
        ));
        assert_eq!(log.history_for_operation(&req.operation)?.len(), 1);
        Ok(())
    }
}
