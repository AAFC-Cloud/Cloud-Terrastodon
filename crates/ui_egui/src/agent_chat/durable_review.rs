use super::agent_chat_deferred_permit_stage::AgentChatDeferredPermitStage;

use super::agent_chat_pipeline_permission::AgentChatPipelinePermission;
use super::agent_chat_pipeline_review::AgentChatPipelineReview;

use super::agent_chat_output_sharing_choice::AgentChatOutputSharingChoice;
use super::agent_chat_pipeline_review_action::AgentChatPipelineReviewAction as Action;
use super::agent_chat_review::AgentChatReview;
use super::agent_chat_review_decision::AgentChatReviewDecision;
use super::agent_chat_transcript_action::AgentChatTranscriptAction;
use super::durable_page::DurablePage;
use crate::review_response_draft_editor::ReviewResponseDraftEditor as Editor;
use cloud_terrastodon_execution::CallerPrincipal;
use cloud_terrastodon_execution::ExecutionOrigin::User;
use cloud_terrastodon_execution::OperationAuthorizationDecisionLog;
use cloud_terrastodon_execution::OperationAuthorizationDecisionResponse;
use cloud_terrastodon_execution::{
    DenyContinuationMode, ExecutionOrigin, OperationAuthorizationDecisionRequest,
    OutputDisclosureChoice, PermitResponseDraft, ReviewResponseDraft,
};
use cloud_terrastodon_ollama_types::OllamaMessage;
use cloud_terrastodon_ollama_types::OllamaMessageRole;
use cloud_terrastodon_shell::AgentApprovalRule as Rule;
use cloud_terrastodon_shell::AgentApprovalTarget;
use cloud_terrastodon_shell::agent_chat::*;
use eframe::egui::Ui;
use eyre::Result;
use jiff::Timestamp;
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
                        &scope_context,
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
        let mut review = match app.agent_chat.pending_reviews.remove(&id) {
            Some((rev, editor)) if rev == revision => editor,
            _ => Self::new(app, chat, call)?,
        };
        let rules = app.rules;
        let store = rules.chats();
        let mut permissions = vec![];
        let mut reviewed = vec![];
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
                                let granted = approval
                                    .permissions
                                    .iter()
                                    .map(|(index, _)| *index)
                                    .collect();
                                permissions
                                    .extend(approval.permissions.into_iter().map(|(_, p)| p));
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
                let (once, submit) = Editor::buttons(ui, valid);
                if advanced.is_some() {
                    advanced
                } else if ui.button("Retry").clicked() {
                    Some(ChatReviewChoice::Retry)
                } else if submit {
                    let mut sharing = if *output == Rule::Deny {
                        Rule::Deny
                    } else {
                        Rule::Allow
                    };
                    let mut granted = vec![];
                    let mut deny = None;
                    for (index, request, editor) in editors.iter() {
                        match if once {
                            ReviewResponseDraft::allow_once(request)?
                        } else {
                            editor.draft()
                        } {
                            ReviewResponseDraft::Deny(d) => {
                                deny = Some(ChatReviewChoice::Deny {
                                    reason: Some(d.reason),
                                    stop: d.continuation == DenyContinuationMode::Stop,
                                });
                                break;
                            }
                            ReviewResponseDraft::Permit(p) => {
                                sharing = match (sharing, p.output_disclosure) {
                                    (Rule::Deny, _)
                                    | (_, OutputDisclosureChoice::KeepHiddenFromModel) => {
                                        Rule::Deny
                                    }
                                    (Rule::Ask, _)
                                    | (_, OutputDisclosureChoice::ReviewOutputFirst) => Rule::Ask,
                                    _ => Rule::Allow,
                                };
                                let mut permit =
                                    p.into_permit_details(request, Timestamp::now())?;
                                permit.review_tx_id = Some(PermitResponseDraft::transaction_id(
                                    &id.to_string(),
                                    &call.id.to_string(),
                                    revision,
                                    *index,
                                ));
                                reviewed.push((request.clone(), permit));
                                granted.push(*index);
                            }
                        }
                    }
                    if deny.is_some() {
                        reviewed.clear();
                    }
                    Some(deny.unwrap_or(ChatReviewChoice::Run {
                        granted,
                        sharing,
                        deferred: vec![],
                    }))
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
                    permissions.extend(reply.promoted_permissions.into_iter().map(|(_, p)| p));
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
        let call = call.id;
        let rules = rules.clone();
        let resume = chat.driver.is_none() && !chat.status.paused;
        super::durable_chat::background(ui, id, move |ctx| {
            store.submit_review(id, call, revision, choice, || {
                for (request, permit) in reviewed {
                    OperationAuthorizationDecisionLog::open_shared(rules.decision_log_path())?
                        .record_decision_for_request(
                            &request,
                            OperationAuthorizationDecisionResponse::permit(permit),
                        )?;
                }
                for (index, permission) in permissions.iter_mut().enumerate() {
                    if let AgentChatPipelinePermission::RecordPermit(p) = permission {
                        p.review_tx_id = Some(PermitResponseDraft::transaction_id(
                            &id.to_string(),
                            &call.to_string(),
                            revision,
                            index,
                        ));
                    }
                }
                Self::save(&rules, permissions)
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

    fn save(
        rules: &cloud_terrastodon_shell::AgentApprovalStore,
        permissions: Vec<AgentChatPipelinePermission>,
    ) -> Result<()> {
        let mut saved = vec![];
        for permission in permissions {
            match permission {
                AgentChatPipelinePermission::SaveRule(rule) => saved.push(rule),
                AgentChatPipelinePermission::RecordPermit(mut permit) => {
                    permit.granted_by = Some(CallerPrincipal::Human);
                    OperationAuthorizationDecisionLog::open_shared(rules.decision_log_path())?
                        .record_decision(OperationAuthorizationDecisionResponse::permit(*permit))?;
                }
            }
        }
        if !saved.is_empty() {
            rules.enable_shell_rules(saved)?;
        }
        Ok(())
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
                super::durable_chat::background(ui, chat.status.chat_id, move |ctx| {
                    let result = Self::save(&rules, vec![permission.clone()])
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
