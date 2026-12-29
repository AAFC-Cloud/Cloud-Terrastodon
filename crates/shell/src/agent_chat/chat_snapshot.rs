use super::ChatChange;
use super::ChatEdits;
use super::ChatEvent;
use super::ChatLimits;
use super::ChatMessage;
use super::ChatState;
use super::ChatStatus;
use super::ChatToolCall;
use super::QueuedMessage;
use eyre::Result;
use eyre::bail;
use eyre::ensure;
use facet::Facet;

/// Projection of the chat at a particular event revision.
#[derive(Clone, Debug, Facet)]
pub struct ChatSnapshot {
    #[facet(skip)]
    pub last_change: String,
    /// Delivery starts a new turn. Steers and rewrites cannot change its scope.
    #[facet(default)]
    pub turn_started_at_revision: Option<u64>,
    #[facet(default)]
    pub request_revision: Option<u64>,
    #[facet(skip)]
    pub measurements: std::collections::HashMap<super::ChatMessageId, super::ChatMeasurement>,
    pub driver: Option<crate::NotebookId>,
    pub status: ChatStatus,
    pub system_prompt: String,
    pub queue: Vec<QueuedMessage>,
    pub edits: ChatEdits,
    pub calls: Vec<ChatToolCall>,
    pub limits: ChatLimits,
    pub measurement: super::ChatMeasurement,
    pub batch: Option<ChatMessage>,
    pub replacement: Option<Vec<ChatMessage>>,
    pub messages: Vec<ChatMessage>,
}

impl ChatSnapshot {
    pub fn policy(&self, rules: &crate::AgentApprovalStore) -> Result<crate::AgentApprovalPolicy> {
        self.apply_policy(rules.load()?)
    }
    pub fn apply_policy(
        &self,
        mut policy: crate::AgentApprovalPolicy,
    ) -> Result<crate::AgentApprovalPolicy> {
        policy.select_profile(&self.status.profile)?;
        Ok(policy)
    }

    pub fn disclosure_requests(
        &self,
        call: &ChatToolCall,
    ) -> Vec<(
        cloud_terrastodon_execution::AuthorizationDecisionRequest,
        bool,
    )> {
        use cloud_terrastodon_execution::AuthorizationDecisionRequest;
        use cloud_terrastodon_execution::ExecutionOrigin;
        use cloud_terrastodon_execution::OperationExecutionResultDisclosureAuthorizationDecisionRequest;
        use cloud_terrastodon_execution::ResultDisclosureOutcomeKind;

        let outcome_kind = match &call.outcome {
            _ if call.execution_denied() => ResultDisclosureOutcomeKind::PolicyDenied,
            super::ChatOutcome::Rejected(_) => ResultDisclosureOutcomeKind::PrepareError,
            super::ChatOutcome::Failed(_) => ResultDisclosureOutcomeKind::ExecutionError,
            super::ChatOutcome::Succeeded(_)
            | super::ChatOutcome::Proposed
            | super::ChatOutcome::Validated
            | super::ChatOutcome::Running
            | super::ChatOutcome::Superseded
            | super::ChatOutcome::Interrupted => ResultDisclosureOutcomeKind::Output,
        };
        let command_line = call.expression().ok();
        let estimated_tokens = call.local_text().map(|text| {
            let plain = strip_ansi_escapes::strip_str(text);
            (plain.len() as u64).div_ceil(4)
        });
        let scope = self.review_scope(call.id);
        let executing: Vec<_> = call
            .stages
            .iter()
            .filter(|entry| entry.review.stage.will_execute)
            .collect();
        if executing.is_empty() {
            let resolved = command_line
                .as_deref()
                .and_then(crate::AgentShellCommand::resolve_failed_expression);
            let (resolved_operation, subspace_snapshot) = match resolved {
                Some((command, snapshot)) => {
                    (Some(command.canonical_operation_name()), Some(snapshot))
                }
                None => (None, None),
            };
            let request =
                OperationExecutionResultDisclosureAuthorizationDecisionRequest::prepare_error(
                    ExecutionOrigin::Agent,
                    scope,
                    resolved_operation,
                    subspace_snapshot,
                    command_line,
                    estimated_tokens,
                );
            return vec![(
                AuthorizationDecisionRequest::result_disclosure(request),
                false,
            )];
        }
        let stage_count = call.stages.len();
        executing
            .into_iter()
            .map(|entry| {
                let stage = entry.restored().stage;
                let base = stage.to_decision_request(ExecutionOrigin::Agent, scope.clone());
                let request = OperationExecutionResultDisclosureAuthorizationDecisionRequest::from_execution_request(
                    base,
                    outcome_kind,
                    command_line.clone(),
                    stage_count,
                    false,
                    estimated_tokens,
                );
                (
                    AuthorizationDecisionRequest::result_disclosure(request),
                    stage.needs_pipeline_input,
                )
            })
            .collect()
    }

    pub fn disclosure_rule(
        &self,
        policy: &crate::AgentApprovalPolicy,
        call: &ChatToolCall,
    ) -> Result<crate::AgentApprovalRule> {
        self.check_disclosure(policy, call, None)
    }

    pub(super) fn check_disclosure(
        &self,
        policy: &crate::AgentApprovalPolicy,
        call: &ChatToolCall,
        history: Option<&crate::RuleHistory>,
    ) -> Result<crate::AgentApprovalRule> {
        let requests = self.disclosure_requests(call);
        policy.disclosure_requests_with_history(&requests, history)
    }

    pub fn model_system_prompt(&self) -> String {
        let id = self.status.chat_id;
        format!(
            "{}\nYour active chat ID is {id}. Supply it explicitly for chat commands.",
            self.system_prompt.replace("{thread_id}", &id.to_string())
        )
    }
    /// The history inspection tools must respect earlier disclosure decisions.
    pub(super) fn visible_to(
        mut self,
        origin: cloud_terrastodon_execution::ExecutionOrigin,
    ) -> Self {
        if origin == cloud_terrastodon_execution::ExecutionOrigin::Agent {
            self.edits.drafts.clear();
            for call in &mut self.calls {
                for stage in &mut call.stages {
                    stage.hide_denial();
                }
                if call.disclosure != super::ChatGate::Allowed
                    && let Some(super::ChatReviewChoice::Deny { reason, .. }) = &mut call.review
                {
                    *reason = None;
                }
                let visible = call
                    .model_reply
                    .as_ref()
                    .map(|r| r.message.content.as_str())
                    .unwrap_or("Result not disclosed");
                call.outcome.restrict(visible);
                if let Some(binding) = call.binding.take() {
                    call.stages.truncate(binding.index);
                }
            }
        }
        self
    }
    pub fn replay(events: &[ChatEvent]) -> Result<Self> {
        let (first, rest) = events
            .split_first()
            .ok_or_else(|| eyre::eyre!("Missing chat creation event"))?;
        let ChatChange::Created {
            model,
            profile,
            title,
            system_prompt,
        } = &first.change
        else {
            bail!("Expected chat creation event");
        };
        ensure!(
            first.revision == 1 && first.supported_schema(),
            "Invalid chat creation revision or schema"
        );
        let mut chat = Self {
            last_change: first.change.describe(&ChatState::Idle).to_owned(),
            turn_started_at_revision: None,
            request_revision: None,
            measurements: Default::default(),
            driver: None,
            status: ChatStatus {
                chat_id: first.chat_id,
                created_at: first.timestamp,
                updated_at: first.timestamp,
                title: title.clone(),
                model: model.clone(),
                profile: profile.clone(),
                revision: 1,
                state: ChatState::Idle,
                paused: false,
                pending: 0,
            },
            system_prompt: system_prompt.clone(),
            queue: vec![],
            messages: vec![],
            edits: ChatEdits::default(),
            calls: vec![],
            limits: ChatLimits::default(),
            measurement: Default::default(),
            batch: None,
            replacement: None,
        };
        for event in rest {
            chat.apply(event)?;
        }
        Ok(chat)
    }
    pub(super) fn apply(&mut self, event: &ChatEvent) -> Result<()> {
        ensure!(
            event.chat_id == self.status.chat_id
                && event.revision == self.status.revision + 1
                && event.supported_schema(),
            "Invalid chat event sequence at revision {}",
            event.revision
        );
        let description = event.change.describe(&self.status.state);
        match &event.change {
            ChatChange::Created { .. } => {
                bail!("Chat already exists");
            }
            ChatChange::Renamed(title) => self.status.title = title.to_string(),
            ChatChange::Model(model) => {
                ensure!(
                    self.status.state.terminal(),
                    "Finish the current turn before switching models"
                );
                self.status.model = model.clone();
                self.measurement = Default::default();
            }
            ChatChange::Permissions { profile } => {
                ensure!(
                    event.actor == cloud_terrastodon_execution::ExecutionOrigin::User,
                    "Chat permissions require a user decision"
                );
                // Replay depends only on the journal. Resolve the profile against
                // the live store at the policy boundary and fail closed if missing.
                if self.status.profile != *profile {
                    self.profile_changed()?;
                    self.status.profile = profile.clone();
                }
            }
            ChatChange::Enqueued(entry) => {
                ensure!(
                    !entry.message.message.content.trim().is_empty()
                        || !entry.message.message.images.is_empty(),
                    "Empty message"
                );
                ensure!(
                    !self.queue.iter().any(|q| q.message.id == entry.message.id)
                        && !self.messages.iter().any(|m| m.id == entry.message.id),
                    "Duplicate message"
                );
                self.queue.push(entry.clone());
            }
            ChatChange::Delivered(id) => {
                ensure!(
                    !self.status.paused
                        && self.status.state.terminal()
                        && self.queue.first().is_some_and(|q| q.message.id == *id),
                    "Message cannot be delivered"
                );
                self.messages.push(self.queue.remove(0).message);
                self.turn_started_at_revision = Some(event.revision);
                self.status.state = ChatState::AwaitingInference { message_id: *id };
            }
            ChatChange::Edit(edit) => self.apply_edit(event, edit)?,
            ChatChange::Driver(driver) => {
                ensure!(
                    !matches!(
                        self.status.state,
                        ChatState::Executing(_) | ChatState::Inferring
                    ),
                    "Wait until the current transition finishes"
                );
                self.driver = *driver;
            }
            ChatChange::Commit { draft, revision } => {
                let source = self
                    .context_draft(*draft)
                    .ok_or_else(|| eyre::eyre!("Unknown context draft"))?;
                ensure!(source.revision == *revision, "Stale context draft");
                let commit = super::ChatContextCommit {
                    draft_id: *draft,
                    source_revision: source.source_revision,
                    committed_at: event.timestamp,
                    deferred: matches!(self.status.state, ChatState::Executing(_)),
                };
                let messages = source.messages.clone();
                self.replace(messages)?;
                self.edits.last_context_commit = Some(commit);
            }
            ChatChange::Progress(progress) => self.advance(progress, event)?,
            ChatChange::Limits(limits) => {
                ensure!(
                    limits
                        .threshold_percent
                        .is_none_or(|p| (1..=100).contains(&p)),
                    "Threshold must be 1–100 percent"
                );
                ensure!(limits.context_tokens != Some(0), "Context must be positive");
                self.limits = limits.clone();
            }
            ChatChange::ReplaceContext(messages) => self.replace(messages.clone())?,
            ChatChange::Paused => {
                ensure!(!self.status.paused, "Already paused");
                self.status.paused = true;
            }
            ChatChange::Resumed => {
                ensure!(self.status.paused, "Not paused");
                self.status.paused = false;
            }
        }
        if let Some(reply) = &event.closing_reply {
            self.messages.push(reply.clone());
        }
        if event.context_commit_superseded {
            ensure!(
                self.has_steer() && self.replacement.take().is_some(),
                "Missing deferred replacement or steering input"
            );
            self.edits.last_context_commit = None;
        }
        self.last_change = match &event.change {
            _ if event.context_commit_superseded => {
                "Steering superseded the deferred context commit"
            }
            ChatChange::Progress(super::ChatProgress::Replied(_)) if self.batch.is_none() => {
                "Tool exchange added to context"
            }
            _ => description,
        }
        .to_owned();
        self.status.revision = event.revision;
        self.status.updated_at = event.timestamp;
        self.status.pending = self.queue.len();
        Ok(())
    }
    fn replace(&mut self, messages: Vec<ChatMessage>) -> Result<()> {
        Self::validate_context(&messages)?;
        ensure!(
            self.replacement.is_none() && !self.has_steer(),
            "Another replacement or steering message is pending"
        );
        if matches!(self.status.state, ChatState::Executing(_)) {
            self.replacement = Some(messages);
        } else {
            ensure!(
                self.status.state.terminal()
                    || matches!(self.status.state, ChatState::AwaitingInference { .. }),
                "Cannot replace during active inference or review"
            );
            self.messages = messages;
        }
        Ok(())
    }
}
