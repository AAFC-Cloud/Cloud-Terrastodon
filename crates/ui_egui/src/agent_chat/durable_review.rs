use super::agent_chat_deferred_permit_stage::AgentChatDeferredPermitStage;
use super::agent_chat_output_sharing_choice::AgentChatOutputSharingChoice;
use super::agent_chat_pipeline_permission::AgentChatPipelinePermission;
use super::agent_chat_pipeline_review::AgentChatPipelineReview;
use super::agent_chat_pipeline_review_action::AgentChatPipelineReviewAction as Action;
use super::agent_chat_review::AgentChatReview;
use super::agent_chat_review_decision::AgentChatReviewDecision;
use super::agent_chat_transcript_action::AgentChatTranscriptAction;
use super::durable_page::DurablePage;
use crate::chat_view::ChatView;
use crate::portal_tab_open::PortalTabOpen;
use crate::portal_tab_target::PortalTabTarget;
use cloud_terrastodon_execution::ExecutionOrigin::User;
use cloud_terrastodon_execution::OperationAuthorizationDecisionLog;
use cloud_terrastodon_execution::OperationAuthorizationDecisionResponse;
use cloud_terrastodon_ollama_types::OllamaMessage;
use cloud_terrastodon_ollama_types::OllamaMessageRole;
use cloud_terrastodon_shell::AgentApprovalRule as Rule;
use cloud_terrastodon_shell::AgentApprovalTarget;
use cloud_terrastodon_shell::agent_chat::*;
use eframe::egui::Ui;
use eyre::Result;
use tokio::sync::mpsc;

pub(super) enum DurableReview {
    Execution(AgentChatPipelineReview, mpsc::UnboundedReceiver<Action>),
    Disclosure(AgentChatReview),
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
        let policy = chat.policy(app.rules)?;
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
                        &scope_context,
                    ));
                }
            }
            return Ok(Self::Disclosure(AgentChatReview {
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
            }));
        }
        let (tx, rx) = mpsc::unbounded_channel();
        let rule = policy.rule(&AgentApprovalTarget::ToolResult);
        let mut review = AgentChatPipelineReview::new(
            call.stages.iter().map(|stage| stage.restored()).collect(),
            Some(tx),
            scope_context,
            offer_scoped_permits,
            rule,
        );
        if let Some(bound) = &call.binding {
            review.mark_completed_prefix(bound.index);
        }
        Ok(Self::Execution(review, rx))
    }

    pub(super) fn show(
        app: &mut DurablePage<'_>,
        ui: &mut Ui,
        chat: &ChatSnapshot,
        call: &ChatToolCall,
        revision: u64,
    ) -> Result<bool> {
        let id = chat.status.chat_id;
        let mut review = match app.agent_chat.pending_reviews.remove(&id) {
            Some((rev, editor)) if rev == revision => editor,
            _ => Self::new(app, chat, call)?,
        };
        let rules = app.rules;
        let store = rules.chats();
        let mut permissions = vec![];
        let mut refinement = None;
        let mut navigation = None;
        let scope = app.scope;
        let choice = match &mut review {
            Self::Execution(pipeline, rx) => {
                if let Some(AgentChatTranscriptAction::Refine(request)) = pipeline
                    .show_with_heading_color(
                        ui,
                        &call.expression()?,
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
                        let granted = approval
                            .permissions
                            .iter()
                            .map(|(index, _)| *index)
                            .collect();
                        permissions.extend(approval.permissions.into_iter().map(|(_, p)| p));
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
                    permissions.extend(reply.promoted_permissions.into_iter().map(|(_, p)| p));
                    decision(reply.decision, |()| ChatReviewChoice::Share)
                })
            }
        };
        if let Some(request) = refinement {
            Self::refine(app, chat, request)?;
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
        store.submit_review(id, call.id, revision, choice, || {
            Self::save(app, permissions)
        })?;
        Ok(true)
    }

    fn save(
        app: &mut DurablePage<'_>,
        permissions: Vec<AgentChatPipelinePermission>,
    ) -> Result<()> {
        let rules = app.rules;
        let mut saved = vec![];
        for permission in permissions {
            match permission {
                AgentChatPipelinePermission::SaveRule(rule) => saved.push(rule),
                AgentChatPipelinePermission::RecordPermit(permit) => {
                    OperationAuthorizationDecisionLog::open_shared(rules.decision_log_path())?
                        .record_decision(OperationAuthorizationDecisionResponse::permit(*permit))?;
                }
            }
        }
        if !saved.is_empty() {
            app.agent_chat.rules = Some(rules.enable_shell_rules(saved)?);
        }
        Ok(())
    }
    fn refine(
        app: &mut DurablePage<'_>,
        chat: &ChatSnapshot,
        request: super::agent_chat_rule_refinement::AgentChatRuleRefinement,
    ) -> Result<()> {
        let store = app.rules.chats();
        let scope = app.scope;
        let prompt = request.initial_message(scope)?;
        let thread = store.create(
            chat.status.model.clone(),
            "Refine permissions".into(),
            chat.system_prompt.clone(),
            User,
        )?;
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
        app.navigation = Some(PortalTabOpen::Current(PortalTabTarget::Chat {
            id: thread.chat_id,
            view: ChatView::Conversation,
        }));
        Ok(())
    }

    pub(super) fn completed(
        app: &mut DurablePage<'_>,
        ui: &mut Ui,
        chat: &ChatSnapshot,
        call: &ChatToolCall,
        error: Option<&str>,
    ) -> Result<()> {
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
                        "{} · execution {:?} · sharing {:?} · {}",
                        call.id,
                        call.execution,
                        call.disclosure,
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
            Some(AgentChatTranscriptAction::Refine(request)) => Self::refine(app, chat, request)?,
            Some(AgentChatTranscriptAction::Promote {
                stage_index,
                permission,
            }) => match Self::save(app, vec![permission.clone()]) {
                Ok(()) => pipeline.apply_stage_promotion(stage_index, permission),
                Err(e) => pipeline
                    .record_stage_error(stage_index, teamy_tracing::DiagnosticReport::new(e)),
            },
            None => {}
        }
        app.agent_chat.completed_reviews.insert(call.id, pipeline);
        Ok(())
    }
}
