use super::agent_chat_state::AgentChat;
use super::durable_page::DurablePage;
use super::durable_review::DurableReview;
use crate::portal_tab_id::PortalTabId;
use crate::portal_tabs::PortalTabs;
use cloud_terrastodon_azure::ArbitraryJson;
use cloud_terrastodon_execution::ArgumentPresentationChoice;
use cloud_terrastodon_execution::ExecutionOrigin::Agent;
use cloud_terrastodon_execution::ExecutionOrigin::User;
use cloud_terrastodon_execution::OperationAuthorizationDecisionLog;
use cloud_terrastodon_execution::OperationAuthorizationDecisionResponse as Response;
use cloud_terrastodon_execution::OperationAuthorizationPermitDetails;
use cloud_terrastodon_execution::OperationAuthorizationScopeContext;
use cloud_terrastodon_execution::OperationAuthorizationStalePermit;
use cloud_terrastodon_execution::PresentedArgumentSlot;
use cloud_terrastodon_execution::PresentedOperationArguments;
use cloud_terrastodon_ollama_types::OllamaChatBody;
use cloud_terrastodon_ollama_types::OllamaMessage;
use cloud_terrastodon_ollama_types::OllamaMessageRole;
use cloud_terrastodon_ollama_types::OllamaToolCall;
use cloud_terrastodon_ollama_types::OllamaToolCallFunction;
use cloud_terrastodon_shell::AgentApprovalRule as Rule;
use cloud_terrastodon_shell::AgentApprovalStore;
use cloud_terrastodon_shell::CloudTerrastodonShellExpression;
use cloud_terrastodon_shell::CommandProfileId;
use cloud_terrastodon_shell::agent_chat::ChatCallId;
use cloud_terrastodon_shell::agent_chat::ChatChange;
use cloud_terrastodon_shell::agent_chat::ChatDelivery;
use cloud_terrastodon_shell::agent_chat::ChatGate;
use cloud_terrastodon_shell::agent_chat::ChatMessage;
use cloud_terrastodon_shell::agent_chat::ChatOutcome;
use cloud_terrastodon_shell::agent_chat::ChatProgress;
use cloud_terrastodon_shell::agent_chat::ChatReviewChoice;
use cloud_terrastodon_shell::agent_chat::ChatReviewStage;
use cloud_terrastodon_shell::agent_chat::ChatSnapshot;
use cloud_terrastodon_shell::agent_chat::ChatState;
use cloud_terrastodon_shell::agent_chat::ChatStore;
use cloud_terrastodon_shell::agent_chat::QueuedMessage;
use eframe::egui::Context;
use eframe::egui::Event;
use eframe::egui::FullOutput;
use eframe::egui::Id;
use eframe::egui::Pos2;
use eframe::egui::RawInput;
use eframe::egui::Rect;
use eframe::egui::Vec2;
use eframe::egui::accesskit::Action;
use eframe::egui::accesskit::ActionRequest;
use eframe::egui::accesskit::Role;
use eframe::egui::accesskit::TreeId;
use eyre::Result;
use jiff::Timestamp;
use std::time::Duration;
use teamy_cancellation::CancellationToken;

pub(super) fn pending_chat(rules: &AgentApprovalStore, command: &str) -> Result<ChatSnapshot> {
    pending_chat_with_profile(rules, command, CommandProfileId::default())
}

fn pending_chat_with_profile(
    rules: &AgentApprovalStore,
    command: &str,
    profile: CommandProfileId,
) -> Result<ChatSnapshot> {
    let store = rules.chats();
    let model = "local".parse()?;
    let id = store
        .create_with_profile(model, "Review".into(), String::new(), User, profile)?
        .chat_id;
    let message = ChatMessage::new(User, OllamaMessage::new(OllamaMessageRole::User, "test"));
    let message_id = message.id;
    store.append(
        id,
        None,
        User,
        ChatChange::Enqueued(QueuedMessage {
            delivery: ChatDelivery::Queue,
            message,
        }),
    )?;
    let delivered = store.append(id, None, User, ChatChange::Delivered(message_id))?;
    let advance = |progress| store.append(id, None, Agent, ChatChange::Progress(progress));
    advance(ChatProgress::Requested(OllamaChatBody {
        model: delivered.status.model,
        messages: delivered
            .messages
            .into_iter()
            .map(|entry| entry.message)
            .collect(),
        stream: true,
        options: None,
        tools: ChatStore::tools(rules)?,
    }))?;
    let mut assistant = OllamaMessage::new(OllamaMessageRole::Assistant, "Checking");
    assistant.tool_calls.push(OllamaToolCall {
        id: Some("call".into()),
        kind: None,
        function: OllamaToolCallFunction {
            index: 0,
            name: "shell_execute".into(),
            arguments: [("command".into(), ArbitraryJson::from_text(command))].into(),
        },
    });
    advance(ChatProgress::Generated {
        assistant: ChatMessage::new(Agent, assistant),
        ids: vec![ChatCallId::default()],
        measurement: None,
    })?;
    let policy = store.snapshot(id)?.policy(rules)?;
    let stages = command
        .parse::<CloudTerrastodonShellExpression>()?
        .approval_evaluations(&policy)?
        .into_iter()
        .map(ChatReviewStage::from)
        .collect();
    let validated = advance(ChatProgress::Validated(stages))?;
    advance(ChatProgress::Execution(ChatGate::Pending {
        revision: validated.status.revision + 1,
    }))
}

pub(super) struct ReviewPage<'a> {
    rules: &'a AgentApprovalStore,
    agent: AgentChat,
    ctx: Context,
    width: f32,
    submitted: bool,
    pane: usize,
}

impl<'a> ReviewPage<'a> {
    pub(super) fn new(rules: &'a AgentApprovalStore, width: f32) -> Result<Self> {
        let ctx = Context::default();
        ctx.enable_accesskit();
        let mut agent = AgentChat::default();
        agent.rules = Some(rules.load()?);
        Ok(Self {
            rules,
            agent,
            ctx,
            width,
            submitted: false,
            pane: 0,
        })
    }

    pub(super) fn frame(&mut self, chat: &ChatSnapshot, event: Option<Event>) -> (FullOutput, f32) {
        let mut right = 0.0;
        self.submitted = false;
        let mut output = self.ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(
                    Pos2::ZERO,
                    Vec2::new(self.width, 1800.0),
                )),
                events: event.into_iter().collect(),
                ..Default::default()
            },
            |ui| {
                ui.set_width(self.width);
                CancellationToken::new()
                    .with_scope(|scope| {
                        let mut page = DurablePage {
                            demo_mode: false,
                            tab: PortalTabId(0),
                            mods: None,
                            agent_chat: &mut self.agent,
                            rules: self.rules,
                            scope: &scope,
                            navigation: None,
                        };
                        let call = &chat.calls[0];
                        match chat.status.state {
                            ChatState::AwaitingApproval { revision, .. }
                            | ChatState::AwaitingDisclosure { revision, .. } => {
                                self.submitted |= ui
                                    .group(|ui| {
                                        ui.push_id(self.pane, |ui| {
                                            DurableReview::show(&mut page, ui, chat, call, revision)
                                        })
                                        .inner
                                    })
                                    .inner?;
                            }
                            _ => DurableReview::completed(&mut page, ui, chat, call, None)?,
                        }
                        eyre::Ok(())
                    })
                    .unwrap();
                right = ui.min_rect().right();
            },
        );
        output.textures_delta.clear();
        (output, right)
    }

    pub(super) fn click(&mut self, chat: &ChatSnapshot, label: &str) {
        let tree = self
            .frame(chat, None)
            .0
            .platform_output
            .accesskit_update
            .unwrap();
        let target_node = tree
            .nodes
            .iter()
            .find(|(_, node)| node.label() == Some(label))
            .unwrap_or_else(|| {
                panic!(
                    "Missing {label} in {:?}",
                    tree.nodes
                        .iter()
                        .filter_map(|(_, node)| node.label().or(node.value()))
                        .collect::<Vec<_>>()
                )
            })
            .0;
        self.frame(
            chat,
            Some(Event::AccessKitActionRequest(ActionRequest {
                action: Action::Click,
                target_tree: TreeId::ROOT,
                target_node,
                data: None,
            })),
        );
    }

    async fn wait_for_write(&self, chat: &ChatSnapshot) -> Result<ChatSnapshot> {
        let id = chat.status.chat_id;
        let writing = Id::new(("chat-projection", id)).with("writing");
        tokio::time::timeout(Duration::from_secs(5), async {
            while self.ctx.data(|d| d.get_temp::<u32>(writing)).is_some() {
                tokio::task::yield_now().await;
            }
        })
        .await?;
        if let Some(error) = self
            .ctx
            .data(|d| d.get_temp::<String>(Id::new(("chat-error", id))))
        {
            eyre::bail!("Review failed · {error}");
        }
        self.rules.chats().snapshot(id)
    }

    pub(super) async fn submit(&mut self, chat: &ChatSnapshot) -> Result<ChatSnapshot> {
        self.click(chat, "Submit");
        if chat.status.state.blocked() {
            assert!(
                self.submitted,
                "The review must report the submitted response"
            );
        }
        self.wait_for_write(chat).await
    }

    fn labels(&mut self, chat: &ChatSnapshot) -> Vec<String> {
        self.frame(chat, None)
            .0
            .platform_output
            .accesskit_update
            .unwrap()
            .nodes
            .iter()
            .filter_map(|(_, node)| node.label().or(node.value()).map(str::to_owned))
            .collect()
    }
}

fn finish_call(
    rules: &AgentApprovalStore,
    chat: &ChatSnapshot,
    review: bool,
) -> Result<ChatSnapshot> {
    let store = rules.chats();
    let advance = |progress| {
        store.append(
            chat.status.chat_id,
            None,
            Agent,
            ChatChange::Progress(progress),
        )
    };
    advance(ChatProgress::Dispatched)?;
    let finished = advance(ChatProgress::Finished(ChatOutcome::Succeeded(
        "saved output".into(),
    )))?;
    advance(ChatProgress::Disclosure(if review {
        ChatGate::Pending {
            revision: finished.status.revision + 1,
        }
    } else {
        ChatGate::Allowed
    }))
}

fn future_permits(
    rules: &AgentApprovalStore,
    chat: &ChatSnapshot,
) -> Result<Vec<OperationAuthorizationPermitDetails>> {
    // Reopen the journal independently. Persisted thread scopes normalize to
    // agent notebook scopes, so check which future calls they actually cover.
    let log = OperationAuthorizationDecisionLog::open(rules.decision_log_path())?;
    let stage = &chat.calls[0].stages[0];
    let next_call = chat.review_scope(ChatCallId::default());
    let other_chat = OperationAuthorizationScopeContext::default().with_thread_id("another-chat");
    let mut permits = Vec::new();
    for response in log.history_for_operation(&stage.review.stage.operation_name)? {
        if let Response::Permit(permit) = response {
            // A journaled review retains the original one-call decision for
            // recovery even though its scope ends with that invocation.
            if !permit.scope.is_persistent() {
                assert_eq!(permit.max_uses, Some(1));
                assert!(!permit.scope.matches_for_origin(Agent, &next_call));
                continue;
            }
            assert!(permit.scope.matches_for_origin(Agent, &next_call));
            assert!(!permit.scope.matches_for_origin(Agent, &other_chat));
            assert!(!permit.scope.matches_for_origin(User, &next_call));
            permits.push(*permit);
        }
    }
    Ok(permits)
}

#[tokio::test]
async fn switching_review_panes_keeps_the_live_draft_and_submits_once() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let rules = AgentApprovalStore::new(dir.path().into());
    let chat = pending_chat(&rules, "echo sample")?;
    let mut page = ReviewPage::new(&rules, 880.)?;
    page.click(&chat, "Response draft");
    let labels = page.labels(&chat).join("\n");
    assert!(
        labels.contains("$request.operation") && labels.contains("EchoCommand"),
        "{labels}"
    );
    page.click(&chat, "Deny");
    page.pane = 1;
    assert!(page.labels(&chat).iter().any(|s| s == "Save denial rule"));
    page.click(&chat, "Save denial rule");
    page.click(&chat, "+ OR group");
    assert!(page.labels(&chat).iter().any(|s| s == "OR"));
    page.pane = 0;
    assert!(page.labels(&chat).iter().any(|s| s == "OR"));
    page.click(&chat, "One call");
    let updated = page.submit(&chat).await?;
    assert_eq!(updated.calls[0].execution, ChatGate::Denied);
    assert_eq!(updated.calls[0].local_text(), Some("Execution denied"));
    Ok(())
}

#[tokio::test]
async fn execution_review_uses_the_pinned_disclosure_rule() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let rules = AgentApprovalStore::new(dir.path().into());
    for (id, expression, expected) in [
        ("review", None, Rule::Ask),
        (
            "share",
            Some("if { $request | is ResultDisclosure } { permit }"),
            Rule::Allow,
        ),
        (
            "withhold",
            Some("if { $request | is ResultDisclosure } { deny --reason restricted }"),
            Rule::Deny,
        ),
    ] {
        let profile = CommandProfileId::new(id)?;
        rules.create_profile(profile.clone(), None)?;
        if let Some(source) = expression {
            let rule = rules.propose_rule(&profile, None, source.parse()?, None)?;
            rules.review_profile_rule(&profile, &rule.id, rule.current.revision, true)?;
        }
        let chat = pending_chat_with_profile(&rules, "echo sample", profile)?;
        let mut page = ReviewPage::new(&rules, 820.0)?;
        page.click(&chat, "Request");
        page.click(&chat, "JSON");
        assert!(page.labels(&chat).iter().any(|label| label == "Copy JSON"));
        page.click(&chat, "Response draft");
        page.click(&chat, "Facet Pretty");
        assert!(
            page.labels(&chat)
                .iter()
                .any(|label| label == "Copy Facet Pretty")
        );
        assert!(!page.submitted);
        page.click(&chat, "Summary");
        let approved = page.submit(&chat).await?;
        assert_eq!(approved.calls[0].execution, ChatGate::Approved);
        let Some(ChatReviewChoice::Run { sharing, .. }) = &approved.calls[0].review else {
            panic!("Missing execution review for {id}");
        };
        assert_eq!(*sharing, expected, "Profile {id}");
    }
    Ok(())
}

#[tokio::test]
async fn deferred_grants_publish_with_disclosure_unless_the_reply_stops() -> Result<()> {
    for (share, stop) in [(true, false), (false, false), (false, true)] {
        let dir = tempfile::tempdir()?;
        let rules = AgentApprovalStore::new(dir.path().into());
        let chat = pending_chat(&rules, "echo hello")?;
        let mut page = ReviewPage::new(&rules, 720.0)?;
        let labels = page.labels(&chat);
        assert!(
            labels
                .iter()
                .any(|text| text == "Refine permissions in new chat")
        );
        assert!(
            !labels
                .iter()
                .any(|text| text == "Advanced pipeline permissions")
        );
        page.click(&chat, "Review output first");
        page.click(&chat, "Decide future permissions after results");
        let approved = page.submit(&chat).await?;
        let Some(ChatReviewChoice::Run {
            sharing,
            deferred,
            granted,
        }) = &approved.calls[0].review
        else {
            panic!("Expected the submitted execution review");
        };
        assert_eq!(*sharing, Rule::Ask);
        assert_eq!(deferred, &[0]);
        assert_eq!(granted, &[0]);
        let disclosure = finish_call(&rules, &approved, true)?;
        page.click(&disclosure, "Response draft");
        page.click(&disclosure, "JSON");
        assert!(
            page.labels(&disclosure)
                .iter()
                .any(|label| label == "Copy JSON")
        );
        assert!(!page.submitted);
        page.click(&disclosure, "Summary");
        let labels = page.labels(&disclosure);
        assert!(labels.iter().any(|text| text == "saved output"));
        page.click(&disclosure, "Permit future calls");
        page.click(&disclosure, "Limit uses");
        assert!(page.labels(&disclosure).iter().any(|text| text == "PT8H"));
        if !share {
            page.click(&disclosure, "Withhold");
            let nodes = page
                .frame(&disclosure, None)
                .0
                .platform_output
                .accesskit_update
                .unwrap()
                .nodes;
            // Read-only diagnostic text also exposes a multiline selection
            // surface. Target the actual editable denial reason, not a result.
            assert!(nodes.iter().any(|(_, node)| node.role() == Role::MultilineTextInput && node.is_read_only()));
            let target_node = nodes
                .iter()
                .find(|(_, node)| node.role() == Role::MultilineTextInput && !node.is_read_only())
                .expect("Editable denial reason")
                .0;
            page.frame(
                &disclosure,
                Some(Event::AccessKitActionRequest(ActionRequest {
                    action: Action::Focus,
                    target_tree: TreeId::ROOT,
                    target_node,
                    data: None,
                })),
            );
            page.frame(&disclosure, Some(Event::Text("  private  ".into())));
            if stop {
                page.click(&disclosure, "Stop");
                assert!(
                    !page
                        .labels(&disclosure)
                        .iter()
                        .any(|text| text == "Permit future calls")
                );
            }
        }
        assert!(future_permits(&rules, &chat)?.is_empty());
        let decided = page.submit(&disclosure).await?;
        let call = &decided.calls[0];
        if share {
            assert_eq!(call.disclosure, ChatGate::Approved);
        } else {
            assert_eq!(call.disclosure, ChatGate::Denied);
            let Some(ChatReviewChoice::Deny {
                reason,
                stop: ended,
            }) = &call.review
            else {
                panic!("Expected a decision to withhold the output");
            };
            assert_eq!(reason.as_deref(), Some("private"));
            assert_eq!(*ended, stop);
        }
        let grants = future_permits(&rules, &chat)?;
        if stop {
            assert!(grants.is_empty());
        } else {
            assert_eq!(grants.len(), 1);
            assert_eq!(grants[0].max_uses, Some(1));
            assert_eq!(grants[0].grant_timespan.unwrap().to_string(), "PT8H");
        }
    }
    Ok(())
}

#[tokio::test]
async fn completed_promotion_preserves_the_call_and_is_pruned_on_close() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let rules = AgentApprovalStore::new(dir.path().into());
    let chat = pending_chat(
        &rules,
        "az resource-group list --account personal --tenant personal",
    )?;
    let mut page = ReviewPage::new(&rules, 820.0)?;
    let approved = page.submit(&chat).await?;
    let finished = finish_call(&rules, &approved, false)?;
    page.click(&finished, "Permit future calls");
    let labels = page.labels(&finished);
    assert!(labels.iter().any(|text| text == "This chat"));
    assert!(!labels.iter().any(|text| text == "Share automatically"));
    assert!(future_permits(&rules, &chat)?.is_empty());
    let saved = page.submit(&finished).await?;
    assert_eq!(saved.status.revision, finished.status.revision);
    assert_eq!(saved.calls[0].disclosure, ChatGate::Allowed);
    let permits = future_permits(&rules, &chat)?;
    assert_eq!(permits.len(), 1);
    assert_eq!(permits[0].max_uses, None);
    let labels = page.labels(&saved);
    assert!(labels.iter().any(|text| text == "Permit recorded"));
    assert!(!labels.iter().any(|text| text == "Submit"));
    let mut tabs = PortalTabs::default();
    page.agent.retain_visible_editors(&tabs);
    assert_eq!(page.agent.completed_reviews.len(), 1);
    tabs.close(0);
    page.agent.retain_visible_editors(&tabs);
    assert!(page.agent.completed_reviews.is_empty());
    Ok(())
}

#[tokio::test]
async fn stage_identity_and_drift_remain_visible_while_refining_a_pending_call() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let rules = AgentApprovalStore::new(dir.path().into());
    let command = "az rg list --account personal --tenant personal";
    let profile = CommandProfileId::new("local-analysis")?;
    rules.create_profile(profile.clone(), None)?;
    let mut chat = pending_chat_with_profile(&rules, command, profile.clone())?;
    let review = &mut chat.calls[0].stages[0].review;
    let tenant = "00000000-0000-0000-0000-000000000001";
    review.stage.presented_arguments = Some(PresentedOperationArguments {
        slots: vec![PresentedArgumentSlot {
            path: vec!["tenant".into()],
            display: "personal".into(),
            canonical_value: tenant.into(),
            choices: vec![
                ArgumentPresentationChoice {
                    label: "personal".into(),
                    value: "personal".into(),
                    is_canonical: false,
                },
                ArgumentPresentationChoice {
                    label: tenant.into(),
                    value: tenant.into(),
                    is_canonical: true,
                },
            ],
            unresolved_note: None,
        }],
    });
    review.evaluation.stale_permit = Some(OperationAuthorizationStalePermit {
        permit_id: OperationAuthorizationPermitDetails::new_permit_id(),
        granted_at: Timestamp::UNIX_EPOCH,
        drift_diagnostic: "child operation added Write effect".into(),
    });
    let mut page = ReviewPage::new(&rules, 900.0)?;
    let labels = page.labels(&chat);
    for needle in [
        "personal",
        "Action subspace",
        "AzureResourceGroupListRequest",
        "Operation definition changed",
    ] {
        assert!(
            labels.iter().any(|text| text.contains(needle)),
            "Missing {needle} in {labels:?}"
        );
    }
    page.click(&chat, "This chat");
    page.click(&chat, "Refine permissions in new chat");
    let unchanged = page.wait_for_write(&chat).await?;
    assert_eq!(unchanged.status.revision, chat.status.revision);
    let refined = rules
        .chats()
        .list()?
        .into_iter()
        .find(|status| status.chat_id != chat.status.chat_id)
        .expect("Created refinement thread");
    assert_eq!(refined.profile, profile);
    let prompt = &rules.chats().snapshot(refined.chat_id)?.queue[0]
        .message
        .message
        .content;
    assert!(prompt.contains(&chat.calls[0].stages[0].review.stage.invocation));
    assert!(page.labels(&chat).iter().any(|text| text == "Limit uses"));
    let approved = page.submit(&chat).await?;
    assert_eq!(approved.calls[0].execution, ChatGate::Approved);
    assert_eq!(future_permits(&rules, &chat)?.len(), 1);
    Ok(())
}

#[tokio::test]
async fn zero_stage_prepare_rejection_shows_full_disclosure_review_tabs_and_preserves_ansi()
-> Result<()> {
    let dir = tempfile::tempdir()?;
    let rules = AgentApprovalStore::new(dir.path().into());
    let store = rules.chats();
    let id = store
        .create("local".parse()?, "Rejected".into(), String::new(), User)?
        .chat_id;
    let user = ChatMessage::new(User, OllamaMessage::new(OllamaMessageRole::User, "help"));
    store.append(
        id,
        None,
        User,
        ChatChange::Enqueued(QueuedMessage {
            delivery: ChatDelivery::Queue,
            message: user.clone(),
        }),
    )?;
    store.append(id, None, User, ChatChange::Delivered(user.id))?;
    let advance = |p| store.append(id, None, Agent, ChatChange::Progress(p));
    advance(ChatProgress::Requested(OllamaChatBody {
        model: "local".parse()?,
        messages: vec![user.message],
        tools: vec![],
        stream: true,
        options: None,
    }))?;
    let call_id = ChatCallId::default();
    let mut assistant = OllamaMessage::new(OllamaMessageRole::Assistant, "");
    assistant.tool_calls.push(OllamaToolCall {
        id: Some("tool-0".into()),
        kind: None,
        function: OllamaToolCallFunction {
            index: 0,
            name: "shell_execute".into(),
            arguments: [(
                "command".into(),
                ArbitraryJson::from_text("tutor shell --help 2>&1 | head -50"),
            )]
            .into(),
        },
    });
    advance(ChatProgress::Generated {
        measurement: None,
        assistant: ChatMessage::new(Agent, assistant),
        ids: vec![call_id],
    })?;
    let styled_rejection =
        "Command could not be prepared: \x1b[31mError: unknown flag: --help\x1b[0m".to_owned();
    let rejected = advance(ChatProgress::Rejected(styled_rejection))?;
    let awaiting = advance(ChatProgress::Disclosure(ChatGate::Pending {
        revision: rejected.status.revision + 1,
    }))?;
    assert!(awaiting.calls[0].stages.is_empty());

    let requests = awaiting.disclosure_requests(&awaiting.calls[0]);
    assert_eq!(requests.len(), 1);
    assert!(requests[0].0.is_result_disclosure());
    assert!(requests[0].0.read_only());
    assert_eq!(
        requests[0].0.as_result_disclosure().unwrap().outcome_kind,
        cloud_terrastodon_execution::ResultDisclosureOutcomeKind::PrepareError
    );

    let mut page = ReviewPage::new(&rules, 860.0)?;
    let labels = page.labels(&awaiting);
    for expected in [
        "Share the rejection with the model?",
        "Summary",
        "Request",
        "Response draft",
        "Rules",
    ] {
        assert!(
            labels.iter().any(|text| text == expected),
            "Missing {expected:?} in {labels:?}"
        );
    }
    assert!(
        labels
            .iter()
            .any(|text| text.contains("unknown flag: --help")),
        "Missing diagnostic text in {labels:?}"
    );
    for expected in [
        "Future results (applied on submit)",
        "Only this result",
        "All prepare errors",
        "Read-only prepare errors",
        "Refine permissions in new chat",
    ] {
        assert!(
            labels.iter().any(|text| text == expected),
            "Missing {expected:?} in {labels:?}"
        );
    }
    Ok(())
}

fn zero_stage_rejected_chat(
    rules: &AgentApprovalStore,
    profile: CommandProfileId,
    command: &str,
) -> Result<ChatSnapshot> {
    let store = rules.chats();
    let id = store
        .create_with_profile(
            "local".parse()?,
            "Rejected".into(),
            String::new(),
            User,
            profile,
        )?
        .chat_id;
    let user = ChatMessage::new(User, OllamaMessage::new(OllamaMessageRole::User, "help"));
    store.append(
        id,
        None,
        User,
        ChatChange::Enqueued(QueuedMessage {
            delivery: ChatDelivery::Queue,
            message: user.clone(),
        }),
    )?;
    store.append(id, None, User, ChatChange::Delivered(user.id))?;
    let advance = |p| store.append(id, None, Agent, ChatChange::Progress(p));
    advance(ChatProgress::Requested(OllamaChatBody {
        model: "local".parse()?,
        messages: vec![user.message],
        tools: vec![],
        stream: true,
        options: None,
    }))?;
    let mut assistant = OllamaMessage::new(OllamaMessageRole::Assistant, "");
    assistant.tool_calls.push(OllamaToolCall {
        id: Some("tool-0".into()),
        kind: None,
        function: OllamaToolCallFunction {
            index: 0,
            name: "shell_execute".into(),
            arguments: [("command".into(), ArbitraryJson::from_text(command))].into(),
        },
    });
    advance(ChatProgress::Generated {
        measurement: None,
        assistant: ChatMessage::new(Agent, assistant),
        ids: vec![ChatCallId::default()],
    })?;
    let rejected = advance(ChatProgress::Rejected(
        "Command could not be prepared: unknown flag".into(),
    ))?;
    advance(ChatProgress::Disclosure(ChatGate::Pending {
        revision: rejected.status.revision + 1,
    }))
}

#[tokio::test]
async fn inline_disclosure_rule_saves_enabled_prepare_error_rule_and_respects_withhold()
-> Result<()> {
    // 1) Sharing + "All prepare errors" saves an enabled permit rule for future prepare rejections.
    let dir = tempfile::tempdir()?;
    let rules = AgentApprovalStore::new(dir.path().into());
    let profile = CommandProfileId::new("agent-prep")?;
    rules.create_profile(profile.clone(), None)?;
    let awaiting = zero_stage_rejected_chat(&rules, profile.clone(), "help shell | head -50")?;
    let mut page = ReviewPage::new(&rules, 900.0)?;

    page.click(&awaiting, "All prepare errors");
    let labels = page.labels(&awaiting);
    assert!(
        labels
            .iter()
            .any(|text| text.contains("outcome_kind") && text.contains("permit")),
        "Expected syntax-highlighted permit preview in {labels:?}"
    );
    assert!(
        labels
            .iter()
            .any(|text| text.contains("Saves and enables this share rule in Profile · agent-prep")),
        "Missing profile save caption in {labels:?}"
    );

    // Clicking "Refine permissions in new chat" creates a refinement chat on the same profile without submitting.
    page.click(&awaiting, "Refine permissions in new chat");
    let unchanged = page.wait_for_write(&awaiting).await?;
    assert_eq!(unchanged.status.revision, awaiting.status.revision);
    let refined = rules
        .chats()
        .list()?
        .into_iter()
        .find(|status| status.chat_id != awaiting.status.chat_id)
        .expect("Created refinement thread for zero-stage prepare rejection");
    assert_eq!(refined.profile, profile);

    let decided = page.submit(&awaiting).await?;
    assert_eq!(decided.calls[0].disclosure, ChatGate::Approved);

    let mut policy = rules.load()?;
    policy.select_profile(&profile)?;
    let unresolved = zero_stage_rejected_chat(&rules, profile.clone(), "bogus-cmd --nope")?;
    assert_eq!(
        unresolved.disclosure_rule(&policy, &unresolved.calls[0])?,
        Rule::Allow
    );

    // 2) Switching to "Withhold" previews and saves a deny rule (never permit).
    let dir_deny = tempfile::tempdir()?;
    let deny_rules = AgentApprovalStore::new(dir_deny.path().into());
    let deny_chat = zero_stage_rejected_chat(
        &deny_rules,
        CommandProfileId::default(),
        "help shell | head -50",
    )?;
    let mut deny_page = ReviewPage::new(&deny_rules, 900.0)?;
    deny_page.click(&deny_chat, "All prepare errors");
    deny_page.click(&deny_chat, "Withhold");
    let labels = deny_page.labels(&deny_chat);
    assert!(
        labels.iter().any(|text| text.contains("deny --reason")
            && text.contains("ResultDisclosureOutcomeKind::PrepareError")),
        "Expected withhold deny preview in {labels:?}"
    );
    assert!(
        !labels.iter().any(
            |text| text.contains("ResultDisclosureOutcomeKind::PrepareError")
                && text.contains("permit")
        ),
        "Withhold mode must never preview a permit rule: {labels:?}"
    );
    let withheld = deny_page.submit(&deny_chat).await?;
    assert_eq!(withheld.calls[0].disclosure, ChatGate::Denied);
    let deny_policy = deny_rules.load()?;
    let next_prepare = zero_stage_rejected_chat(
        &deny_rules,
        CommandProfileId::default(),
        "another-bogus --flag",
    )?;
    assert_eq!(
        next_prepare.disclosure_rule(&deny_policy, &next_prepare.calls[0])?,
        Rule::Deny
    );
    Ok(())
}
