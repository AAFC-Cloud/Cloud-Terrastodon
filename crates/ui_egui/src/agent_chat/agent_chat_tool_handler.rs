use super::agent_chat_account_sign_in::AgentChatAccountSignIn;
use super::agent_chat_call_approval::AgentChatCallApproval;
use super::agent_chat_deferred_permit_stage::AgentChatDeferredPermitStage;
use super::agent_chat_message_body::plain_message_text;
use super::agent_chat_output_buffer::AgentChatOutputBuffer;
use super::agent_chat_output_sharing_choice::AgentChatOutputSharingChoice;
use super::agent_chat_pipeline_permission::AgentChatPipelinePermission;
use super::agent_chat_pipeline_review::AgentChatPipelineReview;
use super::agent_chat_pipeline_review_action::AgentChatPipelineReviewAction;
use super::agent_chat_pipeline_review_outcome::AgentChatPipelineReviewOutcome;
use super::agent_chat_reply_stopped::AgentChatReplyStopped;
use super::agent_chat_review::AgentChatReview;
use super::agent_chat_review_decision::AgentChatReviewDecision;
use super::agent_chat_tool_result::AgentChatToolResult;
use super::agent_chat_tool_result_status::AgentChatToolResultStatus;
use super::agent_chat_turn_event::AgentChatTurnEvent;
use super::agent_tool_result_budget::AgentToolResultBudget;
use super::estimate_text_tokens::estimate_text_tokens;
use crate::capture_gui_failure::capture_gui_failure;
use crate::gui_work_cache::GuiWorkCache;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_app::OutputFormat;
use cloud_terrastodon_auth::CredentialAuthenticationProvider;
use cloud_terrastodon_auth_cli::AgentAccountSignIn;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_execution::OperationAuthorizationArgumentMatch;
use cloud_terrastodon_execution::OperationAuthorizationDecisionLog;
use cloud_terrastodon_execution::OperationAuthorizationDecisionResponse;
use cloud_terrastodon_execution::OperationAuthorizationPermitDetails;
use cloud_terrastodon_execution::OperationAuthorizationScope;
use cloud_terrastodon_execution::OperationAuthorizationScopeContext;
use cloud_terrastodon_ollama::OllamaToolHandler;
use cloud_terrastodon_ollama_types::OllamaToolCall;
use cloud_terrastodon_ollama_types::OllamaToolDefinition;
use cloud_terrastodon_ollama_types::OllamaToolFunctionDefinition;
use cloud_terrastodon_ollama_types::OllamaToolKind;
use cloud_terrastodon_shell::AgentApprovalPolicy;
use cloud_terrastodon_shell::AgentApprovalRule;
use cloud_terrastodon_shell::AgentApprovalStore;
use cloud_terrastodon_shell::AgentApprovalTarget;
use cloud_terrastodon_shell::AgentChatThreadId;
use cloud_terrastodon_shell::AgentShellCommand;
use cloud_terrastodon_shell::AgentShellStage;
use cloud_terrastodon_shell::AgentShellStageEvaluation;
use cloud_terrastodon_shell::CloudTerrastodonShellContext;
use cloud_terrastodon_shell::CloudTerrastodonShellExpression;
use cloud_terrastodon_shell::ShellToolResults;
use eframe::egui::Context;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use jiff::Timestamp;
use std::collections::BTreeSet;
use std::fmt::Write;
use std::sync::Arc;
use std::time::Duration;
use std::time::Instant;
use teamy_cancellation::CancellationScope;
use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::mpsc::unbounded_channel;
use tokio::sync::oneshot;
use tokio::sync::watch;

/// Admits tool calls, parsed shell commands, and disclosure of their results.
pub(super) struct AgentChatToolHandler {
    pub rules: AgentApprovalPolicy,
    pub rule_store: AgentApprovalStore,
    pub decision_log: OperationAuthorizationDecisionLog,
    pub scope_context: OperationAuthorizationScopeContext,
    pub rule_refinement: Option<String>,
    pub thread_id: Option<AgentChatThreadId>,
    pub supports_tools: bool,
    pub work_cache: GuiWorkCache,
    pub live_authentication: Option<watch::Receiver<Arc<CredentialAuthenticationProvider>>>,
    pub tool_results: ShellToolResults,
    pub result_budget: AgentToolResultBudget,
    pub events: UnboundedSender<AgentChatTurnEvent>,
    pub ctx: Context,
}

impl AgentChatToolHandler {
    pub const NAME: &str = AgentApprovalTarget::SHELL_TOOL_NAME;

    pub(super) fn publish(&self, event: AgentChatTurnEvent) -> Result<()> {
        self.events
            .send(event)
            .map_err(|_| eyre::eyre!("agent chat turn closed"))?;
        self.ctx.request_repaint();
        Ok(())
    }

    async fn review(
        &self,
        rule: AgentApprovalRule,
        title: &'static str,
        summary: String,
        notes: &[&'static str],
    ) -> Result<Result<(), Option<String>>> {
        match rule {
            AgentApprovalRule::Allow => Ok(Ok(())),
            AgentApprovalRule::Deny => Ok(Err(None)),
            AgentApprovalRule::Ask => {
                let (answer, decision) = oneshot::channel();
                self.publish(AgentChatTurnEvent::Review(AgentChatReview {
                    title,
                    summary,
                    notes: notes.to_vec(),
                    tool_result_index: None,
                    awaiting_output_disclosure: false,
                    deferred_stages: Vec::new(),
                    offer_scoped_permits: false,
                    scope_context: self.scope_context.clone(),
                    deny_reason: String::new(),
                    answer,
                }))?;
                let reply = decision
                    .await
                    .wrap_err("agent chat approval was dismissed")?;
                reply.decision.into_outcome()
            }
        }
    }

    pub(super) async fn review_pipeline(
        &self,
        prepared: &[AgentShellStage],
        executor: &CloudTerrastodonExecutor,
    ) -> Result<Result<AgentChatPipelineReviewOutcome, Option<String>>> {
        let scope_context = executor.scope_context();
        let tool_result_rule = self.rules.rule(&AgentApprovalTarget::ToolResult);
        let stages = self.evaluate_pipeline(prepared, scope_context)?;
        let denied = stages.iter().any(|stage| {
            stage.stage.will_execute && stage.evaluation.effective_rule == AgentApprovalRule::Deny
        });
        let asks = stages.iter().any(|stage| {
            stage.stage.will_execute && stage.evaluation.effective_rule == AgentApprovalRule::Ask
        });
        if denied || !asks {
            if !denied {
                self.finalize_approved_stages(&stages, &BTreeSet::new(), scope_context)?;
            }
            self.publish(AgentChatTurnEvent::PipelineReview(
                AgentChatPipelineReview::new(
                    stages,
                    None,
                    scope_context.clone(),
                    false,
                    tool_result_rule,
                ),
            ))?;
            return Ok(if denied {
                Err(None)
            } else {
                Ok(AgentChatPipelineReviewOutcome {
                    output_sharing: None,
                    deferred_stages: Vec::new(),
                })
            });
        }

        let (actions, mut receive) = unbounded_channel();
        let offer_scoped_permits = !self.rules.settings.force_approval;
        self.publish(AgentChatTurnEvent::PipelineReview(
            AgentChatPipelineReview::new(
                stages,
                Some(actions),
                scope_context.clone(),
                offer_scoped_permits,
                tool_result_rule,
            ),
        ))?;
        let decision = loop {
            let action = receive
                .recv()
                .await
                .ok_or_else(|| eyre::eyre!("agent pipeline approval was dismissed"))?;
            executor.cancellation().bail_if_cancelled()?;
            match action {
                AgentChatPipelineReviewAction::Retry => self.publish(
                    AgentChatTurnEvent::PipelineReviewRefreshed(
                        self.evaluate_pipeline(prepared, scope_context)?,
                    ),
                )?,
                AgentChatPipelineReviewAction::Decide(decision) => break decision,
            }
        };
        let approval = match decision.into_outcome()? {
            Ok(approval) => approval,
            Err(reason) => return Ok(Err(reason)),
        };
        let refreshed = self.evaluate_pipeline(prepared, scope_context)?;
        if refreshed.iter().any(|stage| {
            stage.stage.will_execute && stage.evaluation.effective_rule == AgentApprovalRule::Deny
        }) {
            return Ok(Err(None));
        }
        let mut rules = Vec::new();
        let mut permits = Vec::new();
        let mut explicit_stage_indexes = BTreeSet::new();
        for (index, permission) in approval.permissions {
            explicit_stage_indexes.insert(index);
            match permission {
                AgentChatPipelinePermission::SaveRule(rule) => rules.push(rule),
                AgentChatPipelinePermission::RecordPermit(permit) => {
                    ensure!(
                        offer_scoped_permits || matches!(permit.scope, OperationAuthorizationScope::ToolCall(_)),
                        "scoped permits are unavailable during forced review"
                    );
                    permits.push(*permit);
                }
            }
        }
        if !rules.is_empty() {
            self.rule_store
                .enable_shell_rules(rules)
                .wrap_err("saving agent shell rules")?;
            self.publish(AgentChatTurnEvent::PipelineRulesSaved)?;
        }
        if !permits.is_empty() {
            for permit in permits {
                self.decision_log
                    .record_decision(OperationAuthorizationDecisionResponse::permit(permit))
                    .wrap_err("recording operation authorization permit")?;
            }
            self.publish(AgentChatTurnEvent::PipelinePermitsRecorded)?;
        }
        self.finalize_approved_stages(&refreshed, &explicit_stage_indexes, scope_context)?;
        let deferred_stages = approval
            .deferred_stages
            .into_iter()
            .filter_map(|index| refreshed.get(index))
            .filter(|evaluated| {
                evaluated.stage.will_execute && evaluated.stage.rule_change.is_none()
            })
            .map(|evaluated| evaluated.stage.clone())
            .collect();
        Ok(Ok(AgentChatPipelineReviewOutcome {
            output_sharing: approval.output_sharing,
            deferred_stages,
        }))
    }

    fn finalize_approved_stages(
        &self,
        stages: &[AgentShellStageEvaluation],
        explicit_stage_indexes: &BTreeSet<usize>,
        scope_context: &OperationAuthorizationScopeContext,
    ) -> Result<()> {
        let now = Timestamp::now();
        for (index, evaluated) in stages.iter().enumerate() {
            if !evaluated.stage.will_execute {
                continue;
            }
            let covered_by_rule = !evaluated.evaluation.matched_rule_ids.is_empty();
            let covered_by_log = evaluated.evaluation.matched_permit.is_some()
                && evaluated.evaluation.matched_permit_uses.is_some();
            if covered_by_log
                && evaluated.stage.subspace_snapshot().children.is_empty()
                && evaluated.stage.read_scope()?.is_none()
                && let Some(permit) = &evaluated.evaluation.matched_permit
            {
                // Non-Operation shell commands do not pass through executor.execute(),
                // so record their permit use here to enforce call budgets uniformly.
                self.decision_log.record_use(
                    permit.permit_id,
                    evaluated.stage.operation_name.clone(),
                    now,
                )?;
                continue;
            }
            if covered_by_rule || covered_by_log || explicit_stage_indexes.contains(&index) {
                continue;
            }
            let scope = if let Some(tool_call_id) = &scope_context.tool_call_id {
                OperationAuthorizationScope::ToolCall(tool_call_id.clone())
            } else if let Some(turn_id) = &scope_context.turn_id {
                OperationAuthorizationScope::Turn(turn_id.clone())
            } else if let Some(thread_id) = &scope_context.thread_id {
                OperationAuthorizationScope::Thread(thread_id.clone())
            } else {
                OperationAuthorizationScope::Global
            };
            let argument_match = match &evaluated.stage.canonical_arguments {
                Some(canonical) => {
                    OperationAuthorizationArgumentMatch::StructurallyEquivalent(canonical.clone())
                }
                None => OperationAuthorizationArgumentMatch::AnyArguments,
            };
            let ephemeral = OperationAuthorizationPermitDetails {
                permit_id: OperationAuthorizationPermitDetails::new_permit_id(),
                operation: evaluated.stage.operation_name.clone(),
                granted_at: now,
                grant_timespan: None,
                execution_timeout: None,
                max_uses: Some(1),
                scope,
                argument_match,
                approved_subspace_snapshot: evaluated.stage.subspace_snapshot(),
                rule_id: None,
                note: Some("Ephemeral approval for this tool call".to_owned()),
            };
            self.decision_log
                .record_decision(OperationAuthorizationDecisionResponse::permit(ephemeral))
                .wrap_err("recording ephemeral tool-call authorization permit")?;
        }
        Ok(())
    }

    fn evaluate_pipeline(
        &self,
        prepared: &[AgentShellStage],
        scope_context: &OperationAuthorizationScopeContext,
    ) -> Result<Vec<AgentShellStageEvaluation>> {
        // Read the latest saved shell rules. This turn keeps its original settings
        // and separate tool and result gates.
        let mut policy = self
            .rule_store
            .load()
            .wrap_err("loading agent shell rules")?;
        policy.settings = self.rules.settings;
        let now = Timestamp::now();
        prepared
            .iter()
            .filter(|stage| !stage.will_execute || !stage.needs_pipeline_input)
            .map(|stage| {
                stage.evaluate_with_log(&policy, scope_context, Some(&self.decision_log), now)
            })
            .collect()
    }

    pub(super) fn check_rule_access(&self, prepared: &[AgentShellStage]) -> Result<bool> {
        let mut changes_rules = false;
        for stage in prepared.iter().filter(|stage| stage.will_execute) {
            let command = AgentShellCommand::resolve(&stage.command)?;
            if !command.is_rule_command() {
                continue;
            }
            let Some(target) = self.rule_refinement.as_deref() else {
                eyre::bail!("Agent rule commands are available in permission refinement chats");
            };
            if command.writes_approval_rules() {
                let Some(rule) = &stage.rule_change else {
                    eyre::bail!("the policy change has no prepared rule");
                };
                let target_command = AgentShellCommand::resolve(target)?;
                if let Some(command_arg) = stage.arguments.get("command") {
                    let proposed = AgentShellCommand::resolve(command_arg)?;
                    ensure!(
                        proposed.name == target_command.name,
                        "this refinement chat can change rules for {target:?}. The proposed rule targets {:?}",
                        proposed.name,
                    );
                } else {
                    let target_operation = target_command.canonical_operation_name();
                    ensure!(
                        rule.as_str().contains(&target_operation),
                        "this refinement chat can change rules for {target:?} ({target_operation}). The proposed expression does not reference that operation",
                    );
                }
                changes_rules = true;
            }
        }
        Ok(changes_rules)
    }

    fn reject(&self, message: String, duration: Option<Duration>) -> Result<String> {
        const MAX_REJECTION_BYTES: usize = 8 * 1024;
        let budget = self
            .result_budget
            .available_bytes()
            .clamp(1024, MAX_REJECTION_BYTES);
        let plain = plain_message_text(&message);
        let tool_result = truncate_utf8_for_model(&plain, budget);
        self.publish(AgentChatTurnEvent::Tool {
            message,
            model_text: Some(tool_result.clone()),
            estimated_response_tokens: Some(estimate_text_tokens(&tool_result)),
            duration,
        })?;
        Ok(tool_result)
    }

    pub(super) async fn request_account_sign_in(
        &self,
        sign_in: AgentAccountSignIn,
        cancellation: &CancellationScope,
    ) -> Result<CliOutput> {
        let (started, result) = oneshot::channel();
        self.publish(AgentChatTurnEvent::AccountSignIn(AgentChatAccountSignIn {
            sign_in,
            started,
        }))?;
        let result = result.await;
        cancellation.bail_if_cancelled()?;
        result
            .wrap_err("The Cloud Terrastodon window did not acknowledge the sign-in request")?
            .map_err(|message| eyre::eyre!(message))?;
        Ok(CliOutput::facet(String::from(
            "Cloud Terrastodon started sign-in. Ask the user to complete it in the app or browser and confirm in a new message before retrying the command.",
        )))
    }

    async fn review_output(
        &self,
        output: Result<CliOutput>,
        output_sharing_override: Option<AgentChatOutputSharingChoice>,
        deferred_stages: Vec<AgentShellStage>,
        execution_duration: Duration,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<String> {
        let failed = output.is_err();
        let completion = if failed {
            "The command failed."
        } else {
            "The command succeeded."
        };
        let output = match output {
            Ok(output) => output,
            Err(error) if error.is::<AgentChatReplyStopped>() => return Err(error),
            Err(error) => {
                executor.cancellation().bail_if_cancelled()?;
                let report = capture_gui_failure(error, "Agent shell pipeline failed");
                let mut message = String::from("Command failed");
                for cause in report.report.chain() {
                    write!(message, "\n{cause}")?;
                }
                let diagnostic = plain_message_text(&message);
                self.publish(AgentChatTurnEvent::Tool {
                    message,
                    model_text: None,
                    estimated_response_tokens: None,
                    duration: None,
                })?;
                CliOutput::facet_with_text(diagnostic, |diagnostic, writer, _| {
                    writer.write_all(diagnostic.as_bytes())?;
                    Ok(())
                })
                .with_default_format(OutputFormat::Text)
            }
        };
        let index = self.tool_results.insert(output.clone_value())?;
        let configured_rule = self.rules.rule(&AgentApprovalTarget::ToolResult);
        let rule = match (configured_rule, output_sharing_override) {
            (AgentApprovalRule::Deny, _) => AgentApprovalRule::Deny,
            (_, Some(AgentChatOutputSharingChoice::ShareAutomatically)) => AgentApprovalRule::Allow,
            (_, Some(AgentChatOutputSharingChoice::ReviewBeforeSharing)) => AgentApprovalRule::Ask,
            (rule, None) => rule,
        };
        let budget = self.result_budget.available_bytes();
        let serialized = if rule == AgentApprovalRule::Deny {
            Ok(None)
        } else {
            render_shell_tool_output(&output, budget, executor)
        };
        let withheld_reply = |reason: Option<&str>| match reason {
            Some(reason) => {
                format!("{completion} The user kept tool result #{index} private. Reason: {reason}")
            }
            None => format!("{completion} The user kept tool result #{index} private."),
        };
        let inspection = || {
            if failed {
                return format!(
                    "Use `tool-result show {index} | lines | last` for the last error line, or `tool-result show {index} | select 'word'` for matching lines."
                );
            }
            format!(
                "To inspect its shape, call {} with {{\"command\":\"tool-result show {index} | shape --depth 3\"}}. Use `select FIELD` or a small `limit` in the command to request a smaller result.",
                Self::NAME
            )
        };
        let mut serialization_error = None;
        let (status, payload) = match serialized {
            _ if executor.cancellation().is_cancelled() => {
                (AgentChatToolResultStatus::Cancelled, String::new())
            }
            _ if rule == AgentApprovalRule::Deny => {
                (AgentChatToolResultStatus::Withheld, withheld_reply(None))
            }
            Ok(Some(payload)) if rule == AgentApprovalRule::Allow => {
                (AgentChatToolResultStatus::Shared, payload)
            }
            Ok(Some(payload)) => (AgentChatToolResultStatus::AwaitingApproval, payload),
            Ok(None) => (
                AgentChatToolResultStatus::TooLarge {
                    allowance_bytes: budget,
                },
                format!(
                    "{completion} Tool result #{index} was withheld because its JSON exceeds the current {budget}-byte allowance. {}",
                    inspection()
                ),
            ),
            Err(error) => {
                serialization_error = Some(error);
                (
                    AgentChatToolResultStatus::Unavailable,
                    format!(
                        "{completion} Tool result #{index} could not be shared as JSON. {}",
                        inspection()
                    ),
                )
            }
        };
        let immediate_model_text = (!matches!(
            status,
            AgentChatToolResultStatus::Cancelled | AgentChatToolResultStatus::AwaitingApproval
        ))
        .then(|| payload.clone());
        self.publish(AgentChatTurnEvent::ToolResult(AgentChatToolResult {
            index,
            output,
            status,
            estimated_response_tokens: immediate_model_text
                .as_deref()
                .map(estimate_text_tokens),
            model_text: immediate_model_text,
            execution_duration: Some(execution_duration),
        }))?;
        executor.cancellation().bail_if_cancelled()?;
        if let Some(error) = serialization_error {
            let report = capture_gui_failure(error, "Could not serialize Agent Chat tool result");
            self.publish(AgentChatTurnEvent::Tool {
                message: format!("{:#}", report.report),
                model_text: None,
                estimated_response_tokens: None,
                duration: None,
            })?;
        }
        let awaiting_output_disclosure = status == AgentChatToolResultStatus::AwaitingApproval;
        let has_deferred_permits = !deferred_stages.is_empty();
        if !awaiting_output_disclosure && !has_deferred_permits {
            if status == AgentChatToolResultStatus::Shared {
                self.result_budget.record_shared_bytes(payload.len());
            }
            return Ok(payload);
        }
        let scope_context = executor.scope_context().clone();
        let offer_scoped_permits = !self.rules.settings.force_approval;
        let deferred_reviews: Vec<_> = deferred_stages
            .into_iter()
            .map(|stage| AgentChatDeferredPermitStage::new(stage, &scope_context))
            .collect();
        let (answer, decision) = oneshot::channel();
        let (title, summary) = if awaiting_output_disclosure {
            (
                "Share tool result with the model",
                format!("Tool result #{index} · {} JSON bytes", payload.len()),
            )
        } else {
            (
                "Permit command for future calls",
                format!("Tool result #{index} · {}", status.label()),
            )
        };
        self.publish(AgentChatTurnEvent::Review(AgentChatReview {
            title,
            summary,
            notes: Vec::new(),
            tool_result_index: Some(index),
            awaiting_output_disclosure,
            deferred_stages: deferred_reviews,
            offer_scoped_permits,
            scope_context,
            deny_reason: String::new(),
            answer,
        }))?;
        let reply = decision
            .await
            .wrap_err("tool result review was dismissed")?;
        executor.cancellation().bail_if_cancelled()?;
        let apply_promotions = if awaiting_output_disclosure {
            !matches!(reply.decision, AgentChatReviewDecision::DenyAndStop { .. })
        } else {
            matches!(reply.decision, AgentChatReviewDecision::Approve(()))
        };
        if apply_promotions {
            let mut rules = Vec::new();
            let mut permits = Vec::new();
            let mut promoted_events = Vec::new();
            for (invocation, permission) in reply.promoted_permissions {
                match &permission {
                    AgentChatPipelinePermission::SaveRule(rule) => rules.push(rule.clone()),
                    AgentChatPipelinePermission::RecordPermit(permit) => {
                        ensure!(
                            offer_scoped_permits
                                || matches!(permit.scope, OperationAuthorizationScope::ToolCall(_)),
                            "scoped permits are unavailable during forced review"
                        );
                        permits.push((**permit).clone());
                    }
                }
                promoted_events.push((invocation, permission));
            }
            if !rules.is_empty() {
                self.rule_store
                    .enable_shell_rules(rules)
                    .wrap_err("saving agent shell rules")?;
                self.publish(AgentChatTurnEvent::PipelineRulesSaved)?;
            }
            if !permits.is_empty() {
                for permit in permits {
                    self.decision_log
                        .record_decision(OperationAuthorizationDecisionResponse::permit(permit))
                        .wrap_err("recording operation authorization permit")?;
                }
                self.publish(AgentChatTurnEvent::PipelinePermitsRecorded)?;
            }
            for (invocation, permission) in promoted_events {
                self.publish(AgentChatTurnEvent::PipelineStagePromoted {
                    invocation,
                    permission,
                })?;
            }
            if has_deferred_permits {
                self.publish(AgentChatTurnEvent::PipelineDeferredReviewCompleted)?;
            }
        }
        if !awaiting_output_disclosure {
            match reply.decision.into_outcome() {
                Ok(Ok(())) => {
                    if status == AgentChatToolResultStatus::Shared {
                        self.result_budget.record_shared_bytes(payload.len());
                    }
                    return Ok(payload);
                }
                Ok(Err(reason)) => {
                    let reply_text = withheld_reply(reason.as_deref());
                    self.publish(AgentChatTurnEvent::ToolResultStatus {
                        index,
                        status: AgentChatToolResultStatus::Withheld,
                        model_text: Some(reply_text.clone()),
                        estimated_response_tokens: Some(estimate_text_tokens(&reply_text)),
                    })?;
                    return Ok(reply_text);
                }
                Err(stopped) => {
                    if status == AgentChatToolResultStatus::Shared {
                        self.publish(AgentChatTurnEvent::ToolResultStatus {
                            index,
                            status: AgentChatToolResultStatus::Withheld,
                            model_text: None,
                            estimated_response_tokens: None,
                        })?;
                    }
                    return Err(stopped);
                }
            }
        }
        let status = if matches!(reply.decision, AgentChatReviewDecision::Approve(())) {
            AgentChatToolResultStatus::Shared
        } else {
            AgentChatToolResultStatus::Withheld
        };
        let response = reply.decision.into_outcome().map(|outcome| match outcome {
            Ok(()) => payload,
            Err(reason) => withheld_reply(reason.as_deref()),
        });
        self.publish(AgentChatTurnEvent::ToolResultStatus {
            index,
            status,
            model_text: response.as_ref().ok().cloned(),
            estimated_response_tokens: response.as_deref().ok().map(estimate_text_tokens),
        })?;
        if status == AgentChatToolResultStatus::Shared
            && let Ok(payload) = &response
        {
            self.result_budget.record_shared_bytes(payload.len());
        }
        response
    }
}

impl OllamaToolHandler for AgentChatToolHandler {
    fn definitions(&self) -> Result<Vec<OllamaToolDefinition>> {
        if !self.supports_tools
            || self.rules.rule(&AgentApprovalTarget::ShellTool) == AgentApprovalRule::Deny
        {
            return Ok(Vec::new());
        }
        let shell_context = CloudTerrastodonShellContext::agent_chat(
            self.thread_id.is_some(),
            self.rule_refinement.is_some(),
        );
        let commands = AgentShellCommand::catalogue_for_context(&shell_context)?
            .into_iter()
            .filter(|command| {
                !self.rules.settings.read_only || command.supports_read_only_invocation()
            })
            .map(|command| format!("{}: {}", command.display_name(), command.description))
            .collect::<Vec<_>>()
            .join("\n");
        Ok(vec![OllamaToolDefinition {
            kind: OllamaToolKind::Function,
            function: OllamaToolFunctionDefinition {
                name: Self::NAME.parse()?,
                description: format!(
                    concat!(
                        "Use {} as the only tool name. Pass the entire shell expression as its command string. ",
                        "Join commands with | inside that string to pass the previous result. ",
                        "To inspect saved result 0, call the tool with {{\"command\":\"tool-result show 0 | shape\"}}. ",
                        "For a small projection of resource groups, pass {{\"command\":\"tool-result show 0 | select name, subscription_name | limit 5\"}}. ",
                        "Prefer targeted show commands over list when the target is known, omit --no-cache unless fresh data is needed, and filter saved results with tool-result show N | where ... instead of re-fetching. ",
                        "Example: az resource-group list --account ACCOUNT --tenant TENANT | limit 3. ",
                        "Use account list | select id, alias, namespace to look up configured accounts. ",
                        "Use az tenant list | select tenant_id, aliases, default_account to look up tracked tenants. ",
                        "Use az resource-group list | select name | shape to inspect a type without fetching Azure data. ",
                        "Ask the user if the intended identity is unclear. Use top N or limit N to bound array results.\n",
                        "Available commands:\n{}"
                    ),
                    Self::NAME,
                    commands
                ),
                parameters: facet_json::from_str(
                    r#"{"type":"object","properties":{"command":{"type":"string","description":"Complete shell expression, including any pipe stages, such as tool-result show 0 | shape."}},"required":["command"],"additionalProperties":false}"#,
                )?,
            },
        }])
    }

    fn invoke<'a>(
        &'a self,
        call: &'a OllamaToolCall,
        executor: &'a CloudTerrastodonExecutor,
    ) -> ExecutionFuture<'a, String> {
        Box::pin(async move {
            let mut phase_started = Instant::now();
            if call.function.name.as_str() != Self::NAME {
                return self.reject("Unsupported tool".to_owned(), Some(phase_started.elapsed()));
            }
            let arguments = &call.function.arguments;
            let Some(raw) = arguments.get("command").filter(|value| {
                arguments.len() == 1
                    && value.as_ref().trim_start().starts_with('"')
                    && value.as_ref().len() <= 16 * 1024
            }) else {
                return self.reject(
                    "shell_execute requires one command string".to_owned(),
                    Some(phase_started.elapsed()),
                );
            };
            let command: String = match facet_json::from_str(raw.as_ref()) {
                Ok(command) => command,
                Err(_) => {
                    return self.reject(
                        "Invalid shell_execute command string".to_owned(),
                        Some(phase_started.elapsed()),
                    );
                }
            };
            self.publish(AgentChatTurnEvent::ToolCommand(command.clone()))?;
            let review_started = Instant::now();
            if let Err(reason) = self
                .review(
                    self.rules.rule(&AgentApprovalTarget::ShellTool),
                    "Approve Ollama tool · shell_execute",
                    command.clone(),
                    &[],
                )
                .await?
            {
                return self.reject(
                    format_denial("Tool call denied", reason.as_deref()),
                    Some(review_started.elapsed()),
                );
            }
            executor.cancellation().bail_if_cancelled()?;
            phase_started = Instant::now();
            let expression = match command.parse::<CloudTerrastodonShellExpression>() {
                Ok(expression) => expression,
                Err(error) => {
                    return self.reject(
                        format!("Command rejected: {error:#}"),
                        Some(phase_started.elapsed()),
                    );
                }
            };
            let call_scope = self.scope_context.clone().with_fresh_tool_call_id();
            let rule_engine = match self.rules.shell_rule_engine() {
                Ok(engine) => Arc::new(engine),
                Err(error) => {
                    return self.reject(
                        format!("Command rejected: {error:#}"),
                        Some(phase_started.elapsed()),
                    );
                }
            };
            let mut executor = self
                .refresh_authentication(executor)
                .await?
                .with_origin(ExecutionOrigin::Agent)
                .with_scope_context(call_scope);
            if self.rules.settings.read_only {
                executor = executor.with_read_only_policy();
            }
            let preparation = {
                let prepare_executor = self
                    .work_cache
                    .job_executor(&executor.with_authorization_policy(rule_engine))?;
                if self.rules.settings.read_only {
                    expression
                        .prepare_read_only(&prepare_executor, Some(&self.tool_results))
                        .await
                } else {
                    expression
                        .prepare_with_tool_results(&prepare_executor, &self.tool_results)
                        .await
                }
            };
            let prepared = match preparation {
                Ok(prepared) => prepared,
                Err(error) => {
                    executor.cancellation().bail_if_cancelled()?;
                    return self.reject(
                        format!("Command could not be prepared: {error:#}"),
                        Some(phase_started.elapsed()),
                    );
                }
            };
            if let Err(error) = prepared.ensure_chat_thread_access(self.thread_id) {
                return self.reject(
                    format!("Command rejected: {error:#}"),
                    Some(phase_started.elapsed()),
                );
            }
            let changes_rules = match self.check_rule_access(prepared.stages()) {
                Ok(changes_rules) => changes_rules,
                Err(error) => {
                    return self.reject(
                        format!("Command rejected: {error:#}"),
                        Some(phase_started.elapsed()),
                    );
                }
            };
            let pipeline_review_started = Instant::now();
            let initial_outcome = match self.review_pipeline(prepared.stages(), &executor).await? {
                Ok(outcome) => outcome,
                Err(reason) => {
                    return self.reject(
                        format_denial("Parsed pipeline denied", reason.as_deref()),
                        Some(pipeline_review_started.elapsed()),
                    );
                }
            };
            executor.cancellation().bail_if_cancelled()?;
            let execution_started = Instant::now();
            // Re-read the live GUI authentication provider after approval in
            // case the user signed in or reloaded accounts while reviewing.
            let executor = self.refresh_authentication(&executor).await?;
            let call_approval = AgentChatCallApproval::new(self, initial_outcome);
            let output = async {
                if let Some(sign_in) = prepared.agent_account_sign_in() {
                    return self
                        .request_account_sign_in(sign_in, executor.cancellation())
                        .await;
                }
                // Always bind the activity-scoped cache lazily so no shell
                // stage (including pipelined or anonymous commands) can acquire
                // MyApp.executor's permanent standalone cache handle.
                let job_executor = self.work_cache.job_executor(&executor)?;
                prepared
                    .invoke_with_agent_review(
                        &job_executor,
                        &self.rule_store,
                        self.thread_id,
                        &call_approval,
                    )
                    .await
            }
            .await;
            let execution_duration = execution_started.elapsed();
            let review_outcome = call_approval.into_review_outcome();
            if changes_rules {
                self.publish(AgentChatTurnEvent::PipelineRulesSaved)?;
            }
            let output = output.and_then(|output| {
                let value = output.clone_value();
                output.into_result()?;
                Ok(value)
            });
            self.review_output(
                output,
                review_outcome.output_sharing,
                review_outcome.deferred_stages,
                execution_duration,
                &executor,
            )
            .await
            .map(|reply| self.result_budget.append_turn_meter(reply))
        })
    }
}

impl AgentChatToolHandler {
    pub(super) async fn refresh_authentication(
        &self,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<CloudTerrastodonExecutor> {
        let Some(receiver) = &self.live_authentication else {
            return Ok(executor.clone());
        };
        let mut receiver = receiver.clone();
        loop {
            let provider = receiver.borrow_and_update().clone();
            if !provider.is_closed() {
                return executor.with_authentication(provider);
            }
            // Wait cancellably while an in-flight account operation completes
            // close_and_drain and publishes its replacement provider.
            let changed = tokio::select! {
                biased;
                () = executor.cancellation().cancelled() => {
                    executor.cancellation().bail_if_cancelled()?;
                    return executor.with_authentication(provider);
                }
                result = receiver.changed() => result,
            };
            if changed.is_err() {
                return executor.with_authentication(provider);
            }
        }
    }

    pub(super) fn stage_executor_for_call(
        &self,
        _stage: &AgentShellStage,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<CloudTerrastodonExecutor> {
        let policy = self
            .rule_store
            .load()
            .wrap_err("loading agent shell rules for stage execution")?;
        let engine = policy
            .shell_rule_engine()?
            .with_decision_log(self.decision_log.clone());
        Ok(executor.with_authorization_policy(Arc::new(engine)))
    }
}

fn render_shell_tool_output(
    output: &CliOutput,
    budget: usize,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<String>> {
    let mut writer = AgentChatOutputBuffer::new(budget);
    let result = output.clone_value().write_to(
        Some(OutputFormat::Json),
        false,
        &mut writer,
        executor.cancellation(),
    );
    if writer.exceeded() {
        return Ok(None);
    }
    result.wrap_err("rendering the agent shell result as JSON")?;
    String::from_utf8(writer.into_bytes())
        .map(Some)
        .wrap_err("decoding agent shell output")
}

fn format_denial(prefix: &str, reason: Option<&str>) -> String {
    match reason {
        Some(reason) => format!("{prefix}: {reason}"),
        None => prefix.to_owned(),
    }
}

fn truncate_utf8_for_model(text: &str, max_bytes: usize) -> String {
    if text.len() <= max_bytes {
        return text.to_owned();
    }
    const SUFFIX: &str = "\n… (truncated for context)";
    let keep_bytes = max_bytes.saturating_sub(SUFFIX.len());
    let mut end = keep_bytes.min(text.len());
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    let mut truncated = text[..end].trim_end().to_owned();
    truncated.push_str(SUFFIX);
    truncated
}
