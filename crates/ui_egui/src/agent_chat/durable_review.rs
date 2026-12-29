use super::agent_chat_message_body::show_copyable_layout;
use super::agent_chat_message_body::show_terminal_text;
use super::agent_chat_rule_refinement::AgentChatRuleRefinement;
use super::agent_chat_tool_result::AgentChatToolResult;
use super::agent_chat_tool_result_status::AgentChatToolResultStatus;
use super::disclosure_rule_draft::DisclosureRuleDraft;
use super::durable_chat::background;
use super::durable_chat::typed_result;
use super::durable_grant_promotion::DurableGrantPromotion;
use super::durable_page::DurablePage;
use super::pending_chat_review::PendingChatReview;
use super::review_stage_details::show_stage_details;
use super::rule_highlight::rule_highlight;
use crate::authorization_draft::AuthorizationDraft;
use crate::authorization_review::AuthorizationReview;
use crate::operation_review_card::show_operation_review_card;
use crate::portal_tab_open::PortalTabOpen;
use crate::portal_tab_target::PortalTabTarget;
use crate::preview_resize_grip::show_preview_resize_grip;
use crate::response_tooltip::ResponseTooltip;
use crate::review_response_draft_editor::ReviewResponseDraftEditor as Editor;
use cloud_terrastodon_execution::AuthorizationDecisionRequest;
use cloud_terrastodon_execution::CallerPrincipal;
use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_execution::ExecutionOrigin::User;
use cloud_terrastodon_execution::OperationAuthorizationDecisionLog;
use cloud_terrastodon_execution::OperationAuthorizationDecisionRequest;
use cloud_terrastodon_execution::OutputDisclosureChoice;
use cloud_terrastodon_ollama_types::OllamaMessage;
use cloud_terrastodon_ollama_types::OllamaMessageRole;
use cloud_terrastodon_shell::AgentApprovalRule as Rule;
use cloud_terrastodon_shell::DisclosureRuleScope;
use cloud_terrastodon_shell::ReviewSubmission;
use cloud_terrastodon_shell::ShellRuleExpression;
use cloud_terrastodon_shell::agent_chat::ChatChange;
use cloud_terrastodon_shell::agent_chat::ChatDelivery;
use cloud_terrastodon_shell::agent_chat::ChatGate;
use cloud_terrastodon_shell::agent_chat::ChatMessage;
use cloud_terrastodon_shell::agent_chat::ChatOutcome;
use cloud_terrastodon_shell::agent_chat::ChatReviewChoice;
use cloud_terrastodon_shell::agent_chat::ChatSnapshot;
use cloud_terrastodon_shell::agent_chat::ChatState;
use cloud_terrastodon_shell::agent_chat::ChatToolCall;
use cloud_terrastodon_shell::agent_chat::QueuedMessage;
use eframe::egui::Frame;
use eframe::egui::Id;
use eframe::egui::ScrollArea;
use eframe::egui::Ui;
use eyre::Result;
use eyre::eyre;
use jiff::Timestamp;

pub(super) enum DurableReview {
    Execution {
        editors: Vec<(usize, OperationAuthorizationDecisionRequest, Editor)>,
        output: Rule,
    },
    Disclosure {
        share: bool,
        include_source: bool,
        detailed: Option<String>,
        reason: String,
        stop: bool,
        rule: Box<DisclosureRuleDraft>,
        result: Option<Box<AgentChatToolResult>>,
        requests: Vec<AuthorizationDecisionRequest>,
        deferred: Vec<(usize, DurableGrantPromotion)>,
    },
}

impl DurableReview {
    fn new(app: &DurablePage<'_>, chat: &ChatSnapshot, call: &ChatToolCall) -> Result<Self> {
        let policy = chat.apply_policy(
            app.agent_chat
                .ready_rules()
                .cloned()
                .ok_or_else(|| eyre!("Waiting for chat policy"))?,
        )?;
        let output = chat.disclosure_rule(&policy, call)?;
        if matches!(chat.status.state, ChatState::AwaitingDisclosure { .. }) {
            let mut promotions = Vec::new();
            if let Some(ChatReviewChoice::Run { deferred, .. }) = &call.review {
                for &index in deferred {
                    let stage = call
                        .stages
                        .get(index)
                        .ok_or_else(|| eyre!("Missing deferred stage {index}"))?;
                    if stage.review.stage.will_execute && !stage.review.stage.needs_pipeline_input {
                        promotions.push((index, DurableGrantPromotion::default()));
                    }
                }
            }
            let requests: Vec<_> = if app.demo_mode {
                vec![]
            } else {
                chat.disclosure_requests(call)
                    .into_iter()
                    .map(|(request, _)| request)
                    .collect()
            };
            return Ok(Self::Disclosure {
                share: output != Rule::Deny,
                include_source: false,
                detailed: if app.demo_mode {
                    None
                } else {
                    call.denial_with_rule(&policy)
                },
                reason: String::new(),
                stop: false,
                rule: Box::new(DisclosureRuleDraft::new(&requests)?),
                result: typed_result(app, chat, call)?.map(Box::new),
                requests,
                deferred: promotions,
            });
        }

        let mut editors = Vec::new();
        let scope = chat.review_scope(call.id);
        for (index, item) in call
            .stages
            .iter()
            .enumerate()
            .skip(call.binding.as_ref().map_or(0, |b| b.index))
        {
            let rule = item.review.evaluation.effective_rule;
            if item.review.stage.will_execute
                && !item.review.stage.needs_pipeline_input
                && rule == Rule::Ask
            {
                let request = item
                    .restored()
                    .stage
                    .to_decision_request(ExecutionOrigin::Agent, scope.clone());
                let mut editor = Editor::new(&request)?;
                if output == Rule::Deny || request.has_hidden_inputs() {
                    editor.restrict_disclosure();
                } else if output == Rule::Allow {
                    editor.permit.output_disclosure = OutputDisclosureChoice::ShareAutomatically;
                }
                editors.push((index, request, editor));
            }
        }
        Ok(Self::Execution { editors, output })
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
                        let fields = match ShellRuleExpression::denial_arguments(&req) {
                            Ok(fields) => fields,
                            Err(error) => {
                                ui.colored_label(ui.visuals().error_fg_color, format!("{error:#}"));
                                return;
                            }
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
                                    ui.colored_label(ui.visuals().error_fg_color, format!("{e:#}"));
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
                            background(ui, chat_id, move |ctx| {
                                let policy = store.chats().snapshot(chat_id)?.policy(&store)?;
                                let log = OperationAuthorizationDecisionLog::open_shared(
                                    store.decision_log_path(),
                                )?;
                                let now = Timestamp::now();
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
                                let profile = chat.status.profile.clone();
                                background(ui, chat.status.chat_id, move |ctx| {
                                    let mut batch =
                                        ReviewSubmission::notebook().in_profile(profile);
                                    batch.save_rule(rule)?;
                                    batch.submit(
                                        &OperationAuthorizationDecisionLog::open_shared(
                                            store.decision_log_path(),
                                        )?,
                                        Some(&store),
                                    )?;
                                    ctx.data_mut(|d| d.remove::<String>(report));
                                    Ok(())
                                });
                            }
                        }
                    });
                    ui.data_mut(|d| d.insert_temp(key, draft));
                }
            });
        });
    }

    fn refine(
        app: &mut DurablePage<'_>,
        ui: &Ui,
        chat: &ChatSnapshot,
        request: AgentChatRuleRefinement,
    ) -> Result<()> {
        let store = app.rules.chats();
        let scope = app.scope;
        let prompt = request.initial_message(scope)?;
        let model = chat.status.model.clone();
        let system = chat.system_prompt.clone();
        let id = chat.status.chat_id;
        let profile = chat.status.profile.clone();
        background(ui, id, move |ctx| {
            let thread = store.create_with_profile(
                model,
                "Refine permissions".into(),
                system,
                User,
                profile,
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
            ctx.data_mut(|d| d.insert_temp(Id::new(("refined", id)), thread.chat_id));
            Ok(())
        });
        Ok(())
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
        let key = (app.tab, id);
        let generation = Id::new((
            call.id,
            app.demo_mode,
            app.agent_chat.rules_generation,
            &chat.status.profile,
        ))
        .value();
        let mut review = match app.agent_chat.pending_reviews.remove(&key) {
            Some((rev, rules, editor)) if rev == revision && rules == generation => editor,
            _ => Self::new(app, chat, call)?,
        };
        let mut submission = ReviewSubmission::chat(id, call.id, revision, CallerPrincipal::Human)
            .in_profile(chat.status.profile.clone());
        let pending = PendingChatReview {
            tab: app.tab,
            chat: id,
            call: call.id,
            revision,
            disclosure: matches!(review, Self::Disclosure { .. }),
        };
        let choice = review.response(app, ui, chat, call, &mut submission, pending);
        // Preserve the draft through validation and publication failures. The next
        // journal revision retires it after a successful write.
        app.agent_chat
            .pending_reviews
            .insert(key, (revision, generation, review));
        let Some(choice) = choice? else {
            return Ok(false);
        };
        let call = call.id;
        let rules = app.rules.clone();
        background(ui, id, move |ctx| {
            let updated = rules
                .chats()
                .submit_review(id, call, revision, choice, || {
                    submission.submit(
                        &OperationAuthorizationDecisionLog::open_shared(rules.decision_log_path())?,
                        Some(&rules),
                    )
                })?;
            if updated.driver.is_none()
                && !updated.status.paused
                && !updated.status.state.terminal()
            {
                ctx.data_mut(|d| {
                    d.insert_temp(Id::new(("chat-projection", id)).with("resume"), false)
                });
            }
            Ok(())
        });
        Ok(true)
    }

    fn response(
        &mut self,
        app: &mut DurablePage<'_>,
        ui: &mut Ui,
        chat: &ChatSnapshot,
        call: &ChatToolCall,
        submission: &mut ReviewSubmission,
        pending: PendingChatReview,
    ) -> Result<Option<ChatReviewChoice>> {
        match self {
            Self::Execution { editors, output } => {
                let highlighted = rule_highlight(ui, &call.expression()?);
                show_copyable_layout(ui, highlighted);
                let mut valid = !editors.is_empty();
                let stage_count = editors.len();
                for (position, (index, request, editor)) in editors.iter_mut().enumerate() {
                    if position > 0 {
                        ui.add_space(6.0);
                    }
                    let stage = &call.stages[*index];
                    let once = stage.review.evaluation.requires_confirmation
                        || DurableGrantPromotion::requires_confirmation(&stage.review.stage)?;
                    let badge =
                        (stage_count > 1).then(|| format!("{} of {stage_count}", position + 1));
                    let command = if request.has_hidden_inputs() {
                        request.operation.as_str()
                    } else {
                        stage.review.stage.invocation.as_str()
                    };
                    ui.push_id((call.id, *index), |ui| -> Result<()> {
                        show_operation_review_card(
                            ui,
                            command,
                            badge.as_deref(),
                            |ui| -> Result<()> {
                                show_stage_details(ui, stage);
                                valid &= editor.show(ui, request, once);
                                if !app.demo_mode {
                                    app.navigation = AuthorizationReview::inline_at(
                                        ui,
                                        app.rules,
                                        &chat.status.profile,
                                        &AuthorizationDecisionRequest::execution(request.clone()),
                                        AuthorizationDraft::Execution(Box::new(editor.draft()))
                                            .with_rule(editor.preview_denial()),
                                        app.scope,
                                        Some((pending, *index)),
                                    )
                                    .or(app.navigation.take());
                                }
                                if let Some(refinement) =
                                    AgentChatRuleRefinement::button(ui, &stage.review.stage)
                                {
                                    Self::refine(app, ui, chat, refinement)?;
                                }
                                Ok(())
                            },
                        )
                    })
                    .inner?;
                }
                let submit = Editor::submit(ui, valid);
                if ui
                    .button("Retry")
                    .tooltip_above("Re-evaluate the pipeline using current rules")
                    .clicked()
                {
                    return Ok(Some(ChatReviewChoice::Retry));
                }
                if !submit {
                    return Ok(None);
                }
                for (index, request, editor) in editors.iter() {
                    submission.answer(
                        *index,
                        request,
                        editor.draft(),
                        vec![],
                        editor.saved_denial(request)?,
                    )?;
                }
                let mut choice = submission.choice(*output)?;
                // A stage that keeps output hidden takes precedence over any
                // other stage's request to revisit a grant after disclosure.
                if let ChatReviewChoice::Run {
                    sharing: Rule::Ask,
                    deferred,
                    ..
                } = &mut choice
                {
                    deferred.extend(
                        editors.iter().filter_map(|(index, _, editor)| {
                            editor.defer_promotion.then_some(*index)
                        }),
                    );
                }
                Ok(Some(choice))
            }
            Self::Disclosure {
                share,
                include_source,
                detailed,
                reason,
                stop,
                rule,
                result,
                requests: disclosure_requests,
                deferred,
            } => {
                let rejection = matches!(call.outcome, ChatOutcome::Rejected(_));
                if call.execution_denied() {
                    Self::denial_links(app, ui, chat, call);
                }
                ui.strong(if call.execution_denied() {
                    "Share the denial message with the model?"
                } else if rejection {
                    "Share the rejection with the model?"
                } else {
                    "Share tool result with the model?"
                });
                if rejection {
                    ui.weak("This decision only shares the diagnostic. It does not authorize execution.");
                }
                if detailed.is_some() {
                    ui.add_enabled_ui(*share, |ui| {
                        ui.checkbox(
                            include_source,
                            "Include full rule source for this reply only",
                        );
                    });
                    ui.weak("Saved sharing rules cover the message only. Rule source can contain private arguments.");
                }
                let available = if let Some(result) = result {
                    result.show_preview(ui, None, app.scope, true, &mut app.navigation);
                    result.status == AgentChatToolResultStatus::AwaitingApproval
                } else if let Some(output) = detailed
                    .as_deref()
                    .filter(|_| *include_source && *share)
                    .or_else(|| call.local_text())
                {
                    let id = ui.make_persistent_id(("persisted-output", call.id));
                    let height = ui.data(|d| d.get_temp::<f32>(id)).unwrap_or(280.);
                    ScrollArea::vertical()
                        .id_salt(id)
                        .max_height(height)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            show_terminal_text(ui, output);
                        });
                    show_preview_resize_grip(
                        ui,
                        id,
                        "grip",
                        height,
                        80.0..=1600.0,
                        "Drag to resize tool output",
                    );
                    true
                } else {
                    ui.weak("The result is unavailable for review.");
                    false
                };
                ui.horizontal_wrapped(|ui| {
                    ui.add_enabled_ui(available, |ui| {
                        ui.selectable_value(
                            share,
                            true,
                            if call.execution_denied() {
                                "Share message"
                            } else {
                                "Share output"
                            },
                        );
                    });
                    ui.selectable_value(
                        share,
                        false,
                        if call.execution_denied() {
                            "Generic denial only"
                        } else {
                            "Withhold"
                        },
                    );
                });
                if !*share {
                    ui.label("Reason");
                    ui.text_edit_multiline(reason);
                    ui.horizontal_wrapped(|ui| {
                        ui.selectable_value(stop, false, "Continue");
                        ui.selectable_value(stop, true, "Stop");
                    });
                }
                let draft = if *share && *include_source && detailed.is_some() {
                    AuthorizationDraft::ShareDenialRule
                } else {
                    AuthorizationDraft::disclosure(*share, reason, *stop)
                };
                let rule_scope = &mut rule.scope;
                let mut selected_rule = None;
                let mut rule_valid = true;
                if !app.demo_mode {
                    let applicable = DisclosureRuleScope::applicable(disclosure_requests);
                    let resolved_op =
                        DisclosureRuleScope::single_resolved_operation(disclosure_requests);
                    if rule_scope.is_some_and(|scope| !applicable.contains(&scope)) {
                        *rule_scope = None;
                    }
                    if !applicable.is_empty() {
                        ui.add_space(4.0);
                        ui.weak("Future results (applied on submit)");
                        ui.horizontal_wrapped(|ui| {
                            ui.selectable_value(rule_scope, None, "Only this result")
                                .tooltip_above(
                                    "Apply this decision only to the current tool result",
                                );
                            for scope in applicable {
                                let label = scope.chip_label(resolved_op);
                                let tooltip = scope.tooltip(*share, resolved_op);
                                ui.selectable_value(rule_scope, Some(scope), label)
                                    .tooltip_above(tooltip);
                            }
                        });
                        if let Some(scope) = *rule_scope {
                            match rule.show(ui, disclosure_requests, scope, *share, reason) {
                                Ok(expression) => {
                                    let preview_id = ui.make_persistent_id((
                                        "disclosure-highlight",
                                        &expression,
                                        ui.visuals().dark_mode,
                                        eframe::egui::TextStyle::Monospace.resolve(ui.style()),
                                    ));
                                    let highlighted =
                                        ui.data(|d| d.get_temp(preview_id)).unwrap_or_else(|| {
                                            let job = rule_highlight(
                                                ui,
                                                &expression.diagnostic_definition(),
                                            );
                                            ui.data_mut(|d| d.insert_temp(preview_id, job.clone()));
                                            job
                                        });
                                    Frame::new()
                                        .fill(ui.visuals().faint_bg_color)
                                        .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
                                        .corner_radius(4)
                                        .inner_margin(6.0)
                                        .show(ui, |ui| {
                                            show_copyable_layout(ui, highlighted);
                                        });
                                    ui.weak(format!(
                                        "Saves and enables this {} rule in Profile · {} on Submit",
                                        if *share { "share" } else { "withhold" },
                                        chat.status.profile
                                    ));
                                    selected_rule = Some(expression);
                                }
                                Err(error) => {
                                    ui.colored_label(
                                        ui.visuals().error_fg_color,
                                        format!("{error:#}"),
                                    );
                                    rule_valid = false;
                                }
                            }
                        }
                    }
                    let multiple = disclosure_requests.len() > 1;
                    for (index, request) in disclosure_requests.iter().enumerate() {
                        ui.push_id(("disclosure-review", call.id, index), |ui| {
                            if multiple {
                                ui.strong(request.operation());
                            }
                            app.navigation = AuthorizationReview::inline_at(
                                ui,
                                app.rules,
                                &chat.status.profile,
                                request,
                                draft.clone().with_rule(selected_rule.clone()),
                                app.scope,
                                Some((pending, index)),
                            )
                            .or(app.navigation.take());
                        });
                    }
                    if deferred.is_empty()
                        && let Ok(expression) = call.expression()
                    {
                        let command = resolved_op
                            .map(DisclosureRuleScope::short_operation)
                            .unwrap_or("shell expression");
                        if let Some(request) =
                            AgentChatRuleRefinement::disclosure_button(ui, command, &expression)
                        {
                            Self::refine(app, ui, chat, request)?;
                        }
                    }
                }
                let promote = *share || !*stop;
                let mut valid = (!*share || available) && rule_valid;
                if promote && !deferred.is_empty() {
                    ui.weak("Future calls (applied on submit)");
                    for (index, promotion) in deferred.iter_mut() {
                        ui.push_id(("deferred-stage", *index), |ui| -> Result<()> {
                            let stage = &call.stages[*index].review.stage;
                            ui.monospace(&stage.invocation);
                            valid &= promotion.show(ui, chat, call, *index)?;
                            if let Some(request) = AgentChatRuleRefinement::button(ui, stage) {
                                Self::refine(app, ui, chat, request)?;
                            }
                            Ok(())
                        })
                        .inner?;
                    }
                }
                if !Editor::submit(ui, valid) {
                    return Ok(None);
                }
                if let Some(expression) = selected_rule {
                    submission.save_rule(expression)?;
                }
                if promote {
                    for (index, promotion) in deferred {
                        promotion.append(submission, *index)?;
                    }
                }

                Ok(draft.disclosure_choice())
            }
        }
    }

    fn denial_links(
        app: &mut DurablePage<'_>,
        ui: &mut Ui,
        chat: &ChatSnapshot,
        call: &ChatToolCall,
    ) {
        if app.demo_mode {
            return;
        }
        for stage in &call.stages {
            let evaluation = &stage.review.evaluation;
            if evaluation.effective_rule != Rule::Deny {
                continue;
            }
            for id in &evaluation.matched_rule_ids {
                if let Ok(rule) = id.parse() {
                    app.navigation = PortalTabOpen::from_navigation_response(
                        &ui.link(format!("Deny rule · {id}")),
                        || PortalTabTarget::RuleProfile {
                            profile: chat.status.profile.clone(),
                            rule: Some(rule),
                        },
                    )
                    .or(app.navigation.take());
                }
            }
        }
    }

    pub(super) fn completed(
        app: &mut DurablePage<'_>,
        ui: &mut Ui,
        chat: &ChatSnapshot,
        call: &ChatToolCall,
        error: Option<&str>,
    ) -> Result<()> {
        Self::preview_rules(ui, app, chat, call);
        if call.execution_denied() {
            Self::denial_links(app, ui, chat, call);
        }
        let offer = call.execution == ChatGate::Approved && app.agent_chat.ready_rules().is_some();
        let result = typed_result(app, chat, call)?;
        let mut refinement = None;
        let card = app
            .agent_chat
            .completed_reviews
            .entry((app.tab, call.id))
            .or_default();
        card.show(
            ui,
            call,
            error,
            result.as_ref(),
            app.scope,
            &mut app.navigation,
            app.agent_chat.live.logs.get_mut(&call.id),
            |ui, index, promotion| {
                let record = &call.stages[index].review;
                if offer
                    && record.stage.will_execute
                    && !record.stage.needs_pipeline_input
                    && record.evaluation.effective_rule == Rule::Ask
                {
                    promotion.show_completed(ui, app.rules, chat, call, index)?;
                    if let Some(request) = AgentChatRuleRefinement::button(ui, &record.stage) {
                        refinement = Some(request);
                    }
                }
                Ok(())
            },
        )?;
        if let Some(request) = refinement {
            Self::refine(app, ui, chat, request)?;
        }
        Ok(())
    }
}
