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
use cloud_terrastodon_execution::{
    ExecutionOrigin::User, OperationAuthorizationDecisionLog,
    OperationAuthorizationDecisionResponse,
};
use cloud_terrastodon_ollama_types::{OllamaMessage, OllamaMessageRole};
use cloud_terrastodon_shell::{AgentApprovalRule as Rule, AgentApprovalTarget, agent_chat::*};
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
        let policy = app.rules.load()?;
        let offer_scoped_permits = !policy.settings.force_approval;
        if matches!(chat.status.state, ChatState::AwaitingDisclosure { .. }) {
            let mut deferred_stages = vec![];
            if let Some(ChatReviewChoice::Run { deferred, .. }) = &call.review {
                for &index in deferred {
                    deferred_stages.push(AgentChatDeferredPermitStage::new(
                        call.stages[index].restored().stage,
                        &scope_context,
                    ));
                }
            }
            return Ok(Self::Disclosure(AgentChatReview {
                title: "Share tool result with the model?",
                summary: String::new(),
                notes: vec![],
                tool_result_index: None,
                awaiting_output_disclosure: true,
                deferred_stages,
                offer_scoped_permits,
                scope_context,
                response: Default::default(),
                answer: tokio::sync::oneshot::channel().0,
            }));
        }
        let (tx, rx) = mpsc::unbounded_channel();
        let rule = policy.rule(&AgentApprovalTarget::ToolResult);
        Ok(Self::Execution(
            AgentChatPipelineReview::new(
                call.stages.iter().map(ChatReviewStage::restored).collect(),
                Some(tx),
                scope_context,
                offer_scoped_permits,
                rule,
            ),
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
                editor
                    .show_persisted(ui, output, scope, &mut refinement)
                    .map(|reply| {
                        permissions.extend(reply.promoted_permissions.into_iter().map(|(_, p)| p));
                        decision(reply.decision, |()| ChatReviewChoice::Share)
                    })
            }
        };
        if let Some(request) = refinement {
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
            let mut saved = vec![];
            for permission in permissions {
                match permission {
                    AgentChatPipelinePermission::SaveRule(rule) => saved.push(rule),
                    AgentChatPipelinePermission::RecordPermit(permit) => {
                        OperationAuthorizationDecisionLog::open_shared(rules.decision_log_path())?
                            .record_decision(OperationAuthorizationDecisionResponse::permit(
                                *permit,
                            ))?;
                    }
                }
            }
            if !saved.is_empty() {
                app.agent_chat.rules = Some(rules.enable_shell_rules(saved)?);
            }
            Ok(())
        })?;
        Ok(true)
    }
}
