use super::agent_chat_deferred_permit_stage::AgentChatDeferredPermitStage;
use super::agent_chat_output_sharing_choice::AgentChatOutputSharingChoice;
use super::agent_chat_pipeline_permission::AgentChatPipelinePermission;
use super::agent_chat_pipeline_review::AgentChatPipelineReview;
use super::agent_chat_pipeline_review_action::AgentChatPipelineReviewAction as Action;
use super::agent_chat_review::AgentChatReview;
use super::agent_chat_review_decision::AgentChatReviewDecision;
use super::agent_chat_transcript_action::AgentChatTranscriptAction;
use super::durable_page::DurablePage;
use crate::review_response_draft_editor::ReviewResponseDraftEditor as Editor;
use cloud_terrastodon_execution::CallerPrincipal;
use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_execution::ExecutionOrigin::User;
use cloud_terrastodon_execution::OperationAuthorizationDecisionLog;
use cloud_terrastodon_execution::OperationAuthorizationDecisionRequest;
use cloud_terrastodon_ollama_types::OllamaMessage;
use cloud_terrastodon_ollama_types::OllamaMessageRole;
use cloud_terrastodon_shell::AgentApprovalRule as Rule;
use cloud_terrastodon_shell::AgentApprovalTarget;
use cloud_terrastodon_shell::ReviewSubmission;
use cloud_terrastodon_shell::ShellRuleExpression;
use cloud_terrastodon_shell::agent_chat::*;
use eframe::egui::Ui;
use eyre::Result;
use tokio::sync::mpsc;

pub(super) enum DurableReview {
    Execution(
        Vec<(usize, OperationAuthorizationDecisionRequest, Editor)>,
        bool,
        Rule,
        Box<AgentChatPipelineReview>,
        mpsc::UnboundedReceiver<Action>,
    ),
    Disclosure(Box<AgentChatReview>),
}

fn decision<T>(
    choice: AgentChatReviewDecision<T>,
    approve: impl FnOnce(T) -> ChatReviewChoice,
) -> ChatReviewChoice {
    match choice {
        AgentChatReviewDecision::Approve(value) => approve(value),
        AgentChatReviewDecision::DenyAndContinue { reason } => ChatReviewChoice::Deny {
            reason,
            stop: false,
        },
        AgentChatReviewDecision::DenyAndStop { reason } => {
            ChatReviewChoice::Deny { reason, stop: true }
        }
    }
}

impl DurableReview {
    fn new(app: &DurablePage<'_>, chat: &ChatSnapshot, call: &ChatToolCall) -> Result<Self> {
        let scope_context = chat.review_scope(call.id);
        let policy = chat.apply_policy(
            app.agent_chat
                .rules
                .clone()
                .ok_or_else(|| eyre::eyre!("Waiting for chat policy"))?,
        )?;
        let offer_scoped_permits = !policy.settings.force_approval;
        if matches!(chat.status.state, ChatState::AwaitingDisclosure { .. }) {
            let mut deferred_stages = vec![];
            if let Some(ChatReviewChoice::Run { deferred, .. }) = &call.review {
                for &index in deferred {
                    let Some(stage) = call.stages.get(index) else {
                        eyre::bail!("deferred stage {index} is missing");
                    };
                    deferred_stages.push(AgentChatDeferredPermitStage::new(
                        stage.restored().stage,
                        index,
                    ));
                }
            }
            return Ok(Self::Disclosure(Box::new(AgentChatReview {
                title: if matches!(call.outcome, ChatOutcome::Rejected(_)) {
                    "Share the rejection with the model?"
                } else {
                    "Share tool result with the model?"
                },
                summary: String::new(),
                notes: if policy.settings.force_approval {
                    vec![
                        "Forced review applies to sharing results and errors, even when a command could not run.",
                    ]
                } else if matches!(call.outcome, ChatOutcome::Rejected(_)) {
                    vec![
                        "This decision only shares the diagnostic. It does not authorize execution.",
                    ]
                } else {
                    vec![]
                },
                tool_result_index: None,
                awaiting_output_disclosure: true,
                deferred_stages,
                offer_scoped_permits,
                scope_context,
                response: Default::default(),
            })));
        }
        let mut editors = Vec::new();
        for (index, item) in call
            .stages
            .iter()
            .enumerate()
            .skip(call.binding.as_ref().map_or(0, |b| b.index))
        {
            let item = item.restored();
            if item.stage.will_execute
                && !item.stage.needs_pipeline_input
                && (item.evaluation.effective_rule == Rule::Ask
                    || policy.rule(&AgentApprovalTarget::ShellTool) == Rule::Ask)
                && item.evaluation.effective_rule != Rule::Deny
            {
                let request = item
                    .stage
                    .to_decision_request(ExecutionOrigin::Agent, scope_context.clone());
                let editor = Editor::new(&request)?;
                editors.push((index, request, editor));
            }
        }
        let (tx, rx) = mpsc::unbounded_channel();
        let mut pipeline = AgentChatPipelineReview::new(
            call.stages.iter().map(|stage| stage.restored()).collect(),
            Some(tx),
            scope_context,
            offer_scoped_permits,
            policy.rule(&AgentApprovalTarget::ToolResult),
        );
        if let Some(bound) = &call.binding {
            pipeline.mark_completed_prefix(bound.index);
        }
        Ok(Self::Execution(
            editors,
            !offer_scoped_permits,
            policy.rule(&AgentApprovalTarget::ToolResult),
            Box::new(pipeline),
            rx,
        ))
    }

    /// An editor for future agent calls. It never sends a decision to the
    /// pending review or reconstructs an invocation from console output.
    fn preview_rules(ui: &mut Ui, app: &DurablePage<'_>, chat: &ChatSnapshot, call: &ChatToolCall) {
        if call.stages.is_empty() {
            return;
        }
        ui.push_id(("inspect-policy", call.id), |ui| {
            ui.collapsing("Inspect current policy and preview a rule", |ui| {
                for (index, stage) in call.stages.iter().enumerate() {
                    let restored = stage.restored();
                    if restored.stage.needs_pipeline_input || !restored.stage.will_execute {
                        continue;
                    }
                    let scope = chat.review_scope(call.id);
                    let req = restored
                        .stage
                        .to_decision_request(ExecutionOrigin::Agent, scope.clone());
                    let key = ui.id().with((index, chat.status.revision));
                    let mut draft = ui
                        .data_mut(|d| d.get_temp::<(Rule, Vec<String>)>(key))
                        .unwrap_or((Rule::Ask, vec![]));
                    ui.push_id(index, |ui| {
                        ui.strong(format!(
                            "{} · recorded {}",
                            restored.stage.command, restored.evaluation.effective_rule
                        ));
                        if let Some(reason) = &restored.evaluation.decision_reason {
                            ui.label(reason);
                        }
                        let Ok(fields) = ShellRuleExpression::denial_arguments(&req) else {
                            return;
                        };
                        if !fields.is_empty() {
                            ui.horizontal_wrapped(|ui| {
                                for action in Rule::ALL {
                                    ui.selectable_value(&mut draft.0, action, action.label());
                                }
                            });
                            Editor::select_fields(ui, fields, &mut draft.1);
                        }
                        let proposal = if draft.1.is_empty() {
                            None
                        } else {
                            match ShellRuleExpression::for_agent_fields(
                                &req, &draft.1, draft.0, false,
                            ) {
                                Ok(rule) => Some(rule),
                                Err(e) => {
                                    ui.label(e.to_string());
                                    return;
                                }
                            }
                        };
                        let report = key.with(proposal.as_ref().map(|p| p.as_str()));
                        if let Some(rule) = &proposal {
                            ui.monospace(rule.as_str());
                        }
                        if ui.button("Check current policy").clicked() {
                            let store = app.rules.clone();
                            let chat_id = chat.status.chat_id;
                            let proposal = proposal.clone();
                            super::durable_chat::background(ui, chat_id, move |ctx| {
                                let policy = store.chats().snapshot(chat_id)?.policy(&store)?;
                                let log = OperationAuthorizationDecisionLog::open_shared(
                                    store.decision_log_path(),
                                )?;
                                let now = jiff::Timestamp::now();
                                let describe = |policy| -> Result<String> {
                                    let e = restored
                                        .stage
                                        .evaluate_with_log(&policy, &scope, Some(&log), now)?
                                        .evaluation;
                                    Ok(format!(
                                        "{} · {} {}",
                                        e.effective_rule,
                                        e.matched_rule_ids.join(", "),
                                        e.decision_reason.unwrap_or_default()
                                    ))
                                };
                                let mut summary =
                                    format!("Current · {}", describe(policy.clone())?);
                                if let Some(rule) = proposal {
                                    summary.push_str(&format!(
                                        "\nWith proposal · {}",
                                        describe(policy.with_proposed_rule(rule)?)?
                                    ));
                                }
                                ctx.data_mut(|d| d.insert_temp(report, summary));
                                Ok(())
                            });
                        }
                        if let Some(summary) = ui.data(|d| d.get_temp::<String>(report)) {
                            ui.label(summary);
                            if let Some(rule) = proposal
                                && ui.button("Save for future agent calls").clicked()
                            {
                                let store = app.rules.clone();
                                super::durable_chat::background(
                                    ui,
                                    chat.status.chat_id,
                                    move |ctx| {
                                        let mut batch = ReviewSubmission::notebook();
                                        batch.save_rule(rule)?;
                                        batch.submit(
                                            &OperationAuthorizationDecisionLog::open_shared(
                                                store.decision_log_path(),
                                            )?,
                                            Some(&store),
                                        )?;
                                        ctx.data_mut(|d| d.remove::<String>(report));
                                        Ok(())
                                    },
                                );
                            }
                        }
                    });
                    ui.data_mut(|d| d.insert_temp(key, draft));
                }
            });
        });
    }

    pub(super) fn show(
        app: &mut DurablePage<'_>,
        ui: &mut Ui,
        chat: &ChatSnapshot,
        call: &ChatToolCall,
        revision: u64,
    ) -> Result<bool> {
        let id = chat.status.chat_id;
        if app.agent_chat.ready_rules().is_none() {
            app.agent_chat.show_rules_status(ui);
            return Ok(false);
        }
        Self::preview_rules(ui, app, chat, call);
        let mut review = match app.agent_chat.pending_reviews.remove(&id) {
            Some((rev, editor)) if rev == revision => editor,
            _ => Self::new(app, chat, call)?,
        };
        let rules = app.rules;
        let store = rules.chats();
        let mut permissions = vec![];
        let mut submission = ReviewSubmission::chat(id, call.id, revision, CallerPrincipal::Human);
        let mut refinement = None;
        let mut navigation = None;
        let scope = app.scope;
        let choice = match &mut review {
            Self::Execution(editors, force, output, pipeline, rx) => {
                let expression = call.expression()?;
                let advanced = ui
                    .collapsing("Advanced pipeline permissions", |ui| {
                        if let Some(AgentChatTranscriptAction::Refine(request)) = pipeline
                            .show_with_heading_color(
                                ui,
                                &expression,
                                None,
                                ui.visuals().strong_text_color(),
                                None,
                                None,
                                scope,
                                &mut navigation,
                            )
                        {
                            refinement = Some(request);
                        }
                        rx.try_recv().ok().map(|action| match action {
                            Action::Retry => ChatReviewChoice::Retry,
                            Action::Decide(reply) => decision(reply, |approval| {
                                let mut granted: Vec<usize> = approval
                                    .permissions
                                    .iter()
                                    .map(|(index, _)| *index)
                                    .collect();
                                for (index, request, _) in editors.iter() {
                                    if !granted.contains(index)
                                        && let Ok(cloud_terrastodon_execution::ReviewResponseDraft::Permit(draft)) =
                                            cloud_terrastodon_execution::ReviewResponseDraft::allow_once(request)
                                        && let Ok(permit) = draft.into_permit_details(request, jiff::Timestamp::now())
                                    {
                                        granted.push(*index);
                                        permissions.push((
                                            *index,
                                            AgentChatPipelinePermission::RecordPermit(Box::new(permit)),
                                        ));
                                    }
                                }
                                permissions.extend(approval.permissions);
                                ChatReviewChoice::Run {
                                    granted,
                                    sharing: match approval.output_sharing {
                                        Some(AgentChatOutputSharingChoice::ShareAutomatically) => {
                                            Rule::Allow
                                        }
                                        Some(AgentChatOutputSharingChoice::ReviewBeforeSharing) => {
                                            Rule::Ask
                                        }
                                        None => Rule::Deny,
                                    },
                                    deferred: approval.deferred_stages,
                                }
                            }),
                        })
                    })
                    .body_returned
                    .flatten();
                ui.monospace(expression);
                let mut valid = !editors.is_empty();
                for (index, request, editor) in editors.iter_mut() {
                    ui.push_id((call.id, *index), |ui| {
                        ui.strong(&request.operation);
                        valid &= editor.show(ui, request, *force);
                    });
                }
                let submit = Editor::submit(ui, valid);
                if advanced.is_some() {
                    advanced
                } else if ui.button("Retry").clicked() {
                    Some(ChatReviewChoice::Retry)
                } else if submit {
                    for (index, request, editor) in editors.iter() {
                        submission.answer(
                            *index,
                            request,
                            editor.draft(),
                            vec![],
                            editor.saved_denial(request)?,
                        )?;
                    }
                    Some(submission.choice(*output)?)
                } else {
                    None
                }
            }
            Self::Disclosure(editor) => {
                let output = match &call.outcome {
                    ChatOutcome::Succeeded(s)
                    | ChatOutcome::Rejected(s)
                    | ChatOutcome::Failed(s) => s.as_str(),
                    _ => "",
                };
                let typed = super::durable_chat::typed_result(app, chat, call)?;
                let choice = if let Some(result) = typed {
                    editor.tool_result_index = Some(result.index);
                    editor.show(ui, Some(&result), scope, &mut navigation, &mut refinement)
                } else {
                    editor.show_persisted(ui, output, scope, &mut refinement)
                };
                choice.map(|reply| {
                    permissions.extend(reply.promoted_permissions);
                    decision(reply.decision, |()| ChatReviewChoice::Share)
                })
            }
        };
        if let Some(request) = refinement {
            Self::refine(app, ui, chat, request)?;
        }
        if let Some(open) = navigation {
            app.navigation = Some(open);
        }
        let Some(choice) = choice else {
            app.agent_chat
                .pending_reviews
                .insert(id, (revision, review));
            return Ok(false);
        };
        for (index, permission) in permissions {
            Self::promote(&mut submission, chat, call, index, permission)?;
        }
        let call = call.id;
        let rules = rules.clone();
        let resume = chat.driver.is_none() && !chat.status.paused;
        super::durable_chat::background(ui, id, move |ctx| {
            store.submit_review(id, call, revision, choice, || {
                submission.submit(
                    &OperationAuthorizationDecisionLog::open_shared(rules.decision_log_path())?,
                    Some(&rules),
                )
            })?;
            if resume {
                ctx.data_mut(|d| {
                    d.insert_temp(
                        eframe::egui::Id::new(("chat-projection", id)).with("resume"),
                        false,
                    )
                });
            }
            Ok(())
        });
        Ok(false)
    }

    fn promote(
        submission: &mut ReviewSubmission,
        chat: &ChatSnapshot,
        call: &ChatToolCall,
        index: usize,
        permission: AgentChatPipelinePermission,
    ) -> Result<()> {
        let stage = call
            .stages
            .get(index)
            .ok_or_else(|| eyre::eyre!("Unknown review stage"))?
            .restored()
            .stage;
        match permission {
            AgentChatPipelinePermission::SaveRule(rule) => submission.save_rule(rule),
            AgentChatPipelinePermission::RecordPermit(permit) => submission.grant(
                index,
                &stage.to_decision_request(ExecutionOrigin::Agent, chat.review_scope(call.id)),
                *permit,
                vec![],
            ),
        }
    }
    fn refine(
        app: &mut DurablePage<'_>,
        ui: &Ui,
        chat: &ChatSnapshot,
        request: super::agent_chat_rule_refinement::AgentChatRuleRefinement,
    ) -> Result<()> {
        let store = app.rules.chats();
        let scope = app.scope;
        let prompt = request.initial_message(scope)?;
        let model = chat.status.model.clone();
        let system = chat.system_prompt.clone();
        let id = chat.status.chat_id;
        super::durable_chat::background(ui, id, move |ctx| {
            let thread = store.create(model, "Refine permissions".into(), system, User)?;
            store.append(
                thread.chat_id,
                None,
                User,
                ChatChange::Enqueued(QueuedMessage {
                    delivery: ChatDelivery::Queue,
                    message: ChatMessage::new(
                        User,
                        OllamaMessage::new(OllamaMessageRole::User, prompt),
                    ),
                }),
            )?;
            ctx.data_mut(|d| d.insert_temp(eframe::egui::Id::new(("refined", id)), thread.chat_id));
            Ok(())
        });
        Ok(())
    }

    pub(super) fn completed(
        app: &mut DurablePage<'_>,
        ui: &mut Ui,
        chat: &ChatSnapshot,
        call: &ChatToolCall,
        error: Option<&str>,
    ) -> Result<()> {
        Self::preview_rules(ui, app, chat, call);
        let mut pipeline = match app.agent_chat.completed_reviews.remove(&call.id) {
            Some(view) => view,
            None => AgentChatPipelineReview::recorded(
                call,
                chat.review_scope(call.id),
                app.agent_chat
                    .rules
                    .as_ref()
                    .is_some_and(|policy| !policy.settings.force_approval)
                    && cloud_terrastodon_shell::CommandProfile::resolve_built_in(&chat.profile)?
                        .is_some_and(|p| !p.force_ask),
            ),
        };
        let promotion = eframe::egui::Id::new(("promotion", call.id));
        type Saved = (usize, Result<AgentChatPipelinePermission, String>);
        if let Some((index, result)) =
            ui.data_mut(|d| d.remove_temp::<Option<Saved>>(promotion).flatten())
        {
            match result {
                Ok(permission) => pipeline.apply_stage_promotion(index, permission),
                Err(e) => pipeline.record_stage_error(
                    index,
                    teamy_tracing::DiagnosticReport::new(eyre::eyre!(e)),
                ),
            }
        }
        let result = super::durable_chat::typed_result(app, chat, call)?;
        let expression = call.expression()?;
        let palette =
            super::agent_chat_bubble_palette::AgentChatBubblePalette::for_visuals(ui.visuals());
        let (_, action) = super::agent_chat_transcript::show_aligned_bubble(
            ui,
            eframe::egui::Align::Min,
            ui.available_width().min(880.),
            palette.tool,
            |ui| {
                let action = pipeline.show_with_heading_color(
                    ui,
                    &expression,
                    None,
                    palette.tool.label,
                    error,
                    result.as_ref(),
                    app.scope,
                    &mut app.navigation,
                );
                if let Some(logs) = app.agent_chat.live.logs.get_mut(&call.id) {
                    logs.show(ui);
                }
                ui.collapsing("Tool details", |ui| {
                    ui.label(format!(
                        "{} · execution {} · sharing {} · {}",
                        call.id,
                        super::durable_chat::gate(&call.execution),
                        super::durable_chat::gate(&call.disclosure),
                        humantime::format_duration(std::time::Duration::from_millis(
                            call.execution_millis
                        ))
                    ));
                    let mut detail = String::new();
                    pipeline.write_transcript(&mut detail);
                    ui.monospace(detail);
                });
                action
            },
        );
        match action {
            Some(AgentChatTranscriptAction::Refine(request)) => {
                Self::refine(app, ui, chat, request)?
            }
            Some(AgentChatTranscriptAction::Promote {
                stage_index,
                permission,
            }) => {
                let rules = app.rules.clone();
                let mut submission = ReviewSubmission::notebook();
                Self::promote(&mut submission, chat, call, stage_index, permission.clone())?;
                super::durable_chat::background(ui, chat.status.chat_id, move |ctx| {
                    let result = submission
                        .submit(
                            &OperationAuthorizationDecisionLog::open_shared(
                                rules.decision_log_path(),
                            )?,
                            Some(&rules),
                        )
                        .map(|()| permission)
                        .map_err(|e| format!("{e:#}"));
                    ctx.data_mut(|d| d.insert_temp(promotion, Some((stage_index, result))));
                    Ok(())
                });
            }
            None => {}
        }
        app.agent_chat.completed_reviews.insert(call.id, pipeline);
        Ok(())
    }
}
