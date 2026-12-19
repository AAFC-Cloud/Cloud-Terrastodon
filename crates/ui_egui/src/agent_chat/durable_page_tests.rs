use super::agent_chat_state::AgentChat;
use super::durable_chat::render;
use super::durable_page::DurablePage;
use crate::chat_view::ChatView;
use cloud_terrastodon_azure::ArbitraryJson;
use cloud_terrastodon_cache::WorkCache;
use cloud_terrastodon_execution::AnonymousAuthenticationProvider;
use cloud_terrastodon_execution::CallerPrincipal;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionOrigin::Agent;
use cloud_terrastodon_execution::ExecutionOrigin::User;
use cloud_terrastodon_ollama_types::*;
use cloud_terrastodon_shell::AgentApprovalStore;
use cloud_terrastodon_shell::NotebookId;
use cloud_terrastodon_shell::agent_chat::*;
use eframe::egui::accesskit::Action;
use eframe::egui::accesskit::ActionRequest;
use eframe::egui::accesskit::TreeId;
use eframe::egui::{self};
use eyre::Result;
use std::sync::Arc;
use teamy_cancellation::CancellationToken;

#[tokio::test]
async fn permissions_idle_frames_keep_the_loaded_decision_log() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let rules = AgentApprovalStore::new(dir.path().into());
    let store = rules.chats();
    let id = store
        .create("local".parse()?, "Permissions".into(), String::new(), User)?
        .chat_id;
    let snapshot = store.shared_snapshot(id)?;
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut state = AgentChat::default();
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let mut frame = || {
                let mut output = ctx.run_ui(Default::default(), |ui| {
                    let mut page = DurablePage {
                        tab: crate::portal_tab_id::PortalTabId(0),
                        mods: None,
                        agent_chat: &mut state,
                        rules: &rules,
                        scope: &scope,
                        navigation: None,
                    };
                    render(&mut page, ui, snapshot.clone(), ChatView::Permissions).unwrap();
                });
                output.textures_delta.clear();
                output
                    .platform_output
                    .accesskit_update
                    .unwrap()
                    .nodes
                    .iter()
                    .any(|(_, node)| {
                        node.label().or(node.value()) == Some("No active permits for this chat.")
                    })
            };
            tokio::time::timeout(std::time::Duration::from_secs(5), async {
                while !frame() {
                    tokio::time::sleep(std::time::Duration::from_millis(5)).await;
                }
            })
            .await?;
            std::fs::write(rules.decision_log_path(), "invalid\n")?;
            for _ in 0..6 {
                assert!(frame());
            }
            eyre::Ok(())
        })
        .await
}

#[tokio::test]
async fn limits_idle_frames_and_pointer_drag_commit_once() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let rules = AgentApprovalStore::new(dir.path().into());
    let store = rules.chats();
    let id = store
        .create("local".parse()?, "Limits".into(), String::new(), User)?
        .chat_id;
    let snapshot = store.shared_snapshot(id)?;
    let ctx = egui::Context::default();
    let key = egui::Id::new(("chat-projection", id));
    let mut state = AgentChat::default();
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let mut frame = |events| {
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        let mut page = DurablePage {
                            tab: crate::portal_tab_id::PortalTabId(0),
                            mods: None,
                            agent_chat: &mut state,
                            rules: &rules,
                            scope: &scope,
                            navigation: None,
                        };
                        render(&mut page, ui, snapshot.clone(), ChatView::Limits).unwrap();
                    },
                );
                output.textures_delta.clear();
            };
            let point = tokio::time::timeout(std::time::Duration::from_secs(8), async {
                loop {
                    frame(vec![]);
                    if let Some(rect) =
                        ctx.data(|d| d.get_temp::<egui::Rect>(key.with("context-rect")))
                    {
                        break rect.center();
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(5)).await;
                }
            })
            .await?;
            // A new policy read would now fail. The loaded view must stay interactive.
            std::fs::write(dir.path().join("approvals.json"), "invalid")?;
            for _ in 0..6 {
                frame(vec![]);
            }
            let button = |pos, pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            };
            frame(vec![egui::Event::PointerMoved(point), button(point, true)]);
            let mut pos = point;
            for _ in 0..6 {
                pos.x += 12.;
                frame(vec![egui::Event::PointerMoved(pos)]);
                assert_eq!(store.history(id)?.len(), 1);
                assert!(
                    ctx.data(|d| d.get_temp::<u32>(key.with("writing")))
                        .is_none()
                );
            }
            assert!(
                ctx.dragged_id().is_some(),
                "the input sequence must actually drag a widget"
            );
            frame(vec![button(pos, false)]);
            tokio::time::timeout(std::time::Duration::from_secs(5), async {
                while ctx
                    .data(|d| d.get_temp::<u32>(key.with("writing")))
                    .is_some()
                {
                    tokio::task::yield_now().await;
                }
            })
            .await?;
            assert_eq!(store.history(id)?.len(), 2);
            assert!(store.snapshot(id)?.limits.context_tokens.is_some());
            eyre::Ok(())
        })
        .await
}

#[tokio::test]
async fn chat_parity_standalone_review_and_read_only_history() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let rules = AgentApprovalStore::new(dir.path().into());
    rules.update_settings(|s| s.force_approval = true)?;
    let store = rules.chats();
    let crate::portal_tab_target::PortalTabTarget::Chat {
        id,
        view: ChatView::Conversation,
    } = super::durable_chat::create(&rules, "local".parse()?, "Test".into(), vec![])?
    else {
        panic!("Create must open a standalone conversation")
    };
    assert_eq!(store.list()?[0].chat_id, id);
    let prompt = store.snapshot(id)?.model_system_prompt();
    for command in [
        "context create",
        "context edit",
        "context diff",
        "context commit",
    ] {
        assert!(prompt.contains(command));
    }
    let results = store.session(id)?;
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            );
            let msg = ChatMessage::new(
                User,
                OllamaMessage::new(OllamaMessageRole::User, "repeat this"),
            );
            store.append(
                id,
                None,
                User,
                ChatChange::Enqueued(QueuedMessage {
                    delivery: ChatDelivery::Queue,
                    message: msg.clone(),
                }),
            )?;
            let mut chat = AgentChat::default();chat.rules=Some(rules.load()?);
            let reopened = AgentApprovalStore::new(dir.path().into());
            let ctx = egui::Context::default();
            ctx.enable_accesskit();
            let updates=chat.live.sender.clone();
            let revision_key=std::cell::Cell::new(egui::Id::NULL);
            let mut frame = |view, events| {
                assert!(chat.live.poll(&teamy_tracing::capture::LogBuffer::new()).is_empty());
                let mut run = None;
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        events,
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(1200., 1800.),
                        )),
                        ..Default::default()
                    },
                    |ui| {
                        revision_key.set(ui.make_persistent_id(("revision",id)));
                        let mut page = DurablePage { tab: crate::portal_tab_id::PortalTabId(0),
mods:None,
                            agent_chat: &mut chat,
                            rules: &reopened,
                            scope: executor.cancellation(),
                            navigation: None,
                        };
                        run = render(&mut page, ui, reopened.chats().shared_snapshot(id).unwrap(), view).unwrap();
                    },
                );
                output.textures_delta.clear();
                (output.platform_output, run)
            };
            assert_eq!(frame(ChatView::History, vec![]).1, None);
            // Scrubbing an ordinary conversation must not drive its queued message.
            ctx.data_mut(|data|{data.insert_temp(revision_key.get(),1_u64);});
            let (archive,run)=frame(ChatView::Conversation,vec![]);
            assert_eq!(run,None);
            let archive=archive.accesskit_update.unwrap();
            assert!(archive.nodes.iter().any(|(_,n)|n.label().or(n.value())==Some("Archive · read only")));
            assert!(!archive.nodes.iter().any(|(_,n)|matches!(n.label(),Some("Run"|"Send"|"Submit"))));
            ctx.data_mut(|data|data.remove::<u64>(revision_key.get()));
            store.append(id, None, User, ChatChange::Delivered(msg.id))?;
            let mut current = ChatCallId::default();
            for batch in 0..2 {
                let advance = |p| store.append(id, None, Agent, ChatChange::Progress(p));
                advance(ChatProgress::Requested(OllamaChatBody {
                    model: "local".parse()?,
                    messages: store
                        .snapshot(id)?
                        .messages
                        .into_iter()
                        .map(|m| m.message)
                        .collect(),
                    stream: true,
                    options: None,
                    tools: ChatStore::tools(&rules)?,
                }))?;
                if batch==0{
                    let rev=store.snapshot(id)?.status.revision;
                    for fragment in ["live ","response"]{
                        updates.send(super::chat_update::ChatUpdate::Delta(id,rev,fragment.into())).unwrap();
                    }
                    ctx.memory_mut(|m|m.data.clear());
                    let tree=frame(ChatView::Conversation,vec![]).0.accesskit_update.unwrap();
                    assert!(tree.nodes.iter().any(|(_,n)|n.label().or(n.value()).is_some_and(|v|v.contains("live response"))));
                }
                let mut assistant =
                    OllamaMessage::new(OllamaMessageRole::Assistant, format!("batch {batch}"));
                assistant.tool_calls.push(OllamaToolCall {
                    id: Some(format!("repeat-{batch}")),
                    kind: None,
                    function: OllamaToolCallFunction {
                        index: 0,
                        name: "shell_execute".into(),
                        arguments: [("command".into(), ArbitraryJson::from_text("echo parity"))]
                            .into(),
                    },
                });
                current = ChatCallId::default();
                advance(ChatProgress::Generated {
                    assistant: ChatMessage::new(Agent, assistant),
                    ids: vec![current],
                    measurement: None,
                })?;
                for _ in 0..2 {
                    store
                        .drive(id, &rules, &executor, &results, ChatDriveMode::Step)
                        .await?;
                }
                let state = store.snapshot(id)?.status.state;
                assert!(
                    matches!(state, ChatState::AwaitingApproval { .. }),
                    "{state:?}"
                );
                if batch == 1 {
                    break;
                }
                for _ in 0..8 {
                    match store.snapshot(id)?.status.state {
                        ChatState::AwaitingInference { .. } => break,
                        ChatState::AwaitingApproval { call, revision } => {
                            let chat = store.snapshot(id)?;
                            let record = chat.call(call)?;
                            let scope = chat.review_scope(call);
                            let mut submission = cloud_terrastodon_shell::ReviewSubmission::chat(
                                id,
                                call,
                                revision,
                                cloud_terrastodon_execution::CallerPrincipal::Human,
                            );
                            for (index, stage) in record
                                .stages
                                .iter()
                                .enumerate()
                                .skip(record.binding.as_ref().map_or(0, |b| b.index))
                            {
                                let stage = stage.restored().stage;
                                if !stage.will_execute || stage.needs_pipeline_input {
                                    continue;
                                }
                                let req = stage.to_decision_request(Agent, scope.clone());
                                submission.answer(
                                    index,
                                    &req,
                                    cloud_terrastodon_execution::ReviewResponseDraft::allow_once(
                                        &req,
                                    )?,
                                    vec![],
                                    None,
                                )?;
                            }
                            let choice = submission
                                .choice(cloud_terrastodon_shell::AgentApprovalRule::Allow)?;
                            let log = cloud_terrastodon_execution::OperationAuthorizationDecisionLog::open_shared(
                                rules.decision_log_path(),
                            )?;
                            store.submit_review(id, call, revision, choice, || {
                                submission.submit(&log, Some(&rules))
                            })?;
                        }
                        ChatState::AwaitingDisclosure { call, revision } => {
                            store.submit_review(
                                id,
                                call,
                                revision,
                                cloud_terrastodon_shell::agent_chat::ChatReviewChoice::Share,
                                || Ok(()),
                            )?;
                        }
                        _ => {
                            store
                                .drive(id, &rules, &executor, &results, ChatDriveMode::Step)
                                .await?;
                        }
                    }
                }
            }
            store.append(id, None, User, ChatChange::Driver(Some(NotebookId::new())))?;
            ctx.memory_mut(|m| m.data.clear());
            let read = frame(ChatView::History, vec![]).0.accesskit_update.unwrap();
            for (_, node) in read.nodes {
                assert!(!matches!(
                    node.label(),
                    Some("Submit" | "Release notebook driver" | "Run" | "Send")
                ));
            }
            let tree = frame(ChatView::Conversation, vec![])
                .0
                .accesskit_update
                .unwrap();
            let nodes = |needle: &str| {
                tree.nodes
                    .iter()
                    .filter(|(_, n)| n.label() == Some(needle) || n.value() == Some(needle))
                    .collect::<Vec<_>>()
            };
            assert!(tree.nodes.iter().any(|(_,n)|n.label().or(n.value()).is_some_and(|v|v.contains("Tool result #0"))));
            assert!(!nodes("System prompt").is_empty());
            assert!(!nodes("Rich").is_empty() && !nodes("JSON").is_empty());
            let submits = nodes("Submit");
            let copy=nodes("Copy conversation")[0].0;
            let copied=frame(ChatView::Conversation,vec![egui::Event::AccessKitActionRequest(ActionRequest{
                action:Action::Click,target_tree:TreeId::ROOT,target_node:copy,data:None,
            })]).0;
            assert!(copied.commands.iter().any(|c| matches!(c,egui::OutputCommand::CopyText(text)
                if text.contains("repeat this") && text.contains("batch 0") && !text.contains("batch 1"))));
            assert_eq!(
                submits.len(),
                1,
                "{:?}",
                tree.nodes
                    .iter()
                    .filter_map(|(_, n)| n.label().or(n.value()))
                    .collect::<Vec<_>>()
            );
            let (target, submit) = submits[0];
            let y = submit.bounds().unwrap().y0;
            assert!(nodes("batch 1")[0].1.bounds().unwrap().y0 < y);
            assert!(nodes("Send")[0].1.bounds().unwrap().y0 > y);
            let click = egui::Event::AccessKitActionRequest(ActionRequest {
                action: Action::Click,
                target_tree: TreeId::ROOT,
                target_node: *target,
                data: None,
            });
            assert_eq!(frame(ChatView::Conversation, vec![click]).1, None);
            tokio::time::timeout(std::time::Duration::from_secs(5),async{
                  while ctx.data(|d|d.get_temp::<u32>(egui::Id::new(("chat-projection",id)).with("writing"))).is_some(){tokio::task::yield_now().await;}
            }).await?;
            let decided = reopened.chats().snapshot(id)?;
            assert_eq!(decided.call(current)?.execution, ChatGate::Approved);
            frame(ChatView::Conversation, vec![]);
            assert_eq!(store.snapshot(id)?.status.revision, decided.status.revision);
            assert_eq!(
                store
                    .history(id)?
                    .iter()
                    .filter(|e| matches!(e.change, ChatChange::Progress(ChatProgress::Dispatched)))
                    .count(),
                1
            );
            Ok(())
        })
        .await
}

#[tokio::test]
async fn chat_parity_window_sign_in_reports_launch_and_refreshes_closed_credentials() -> Result<()>
{
    use super::window_chat_host::WindowChatHost;
    use cloud_terrastodon_auth::CloudTerrastodonAccountStore;
    use cloud_terrastodon_auth::CredentialAuthenticationProvider;
    use cloud_terrastodon_auth_cli::AgentAccountSignIn;
    use cloud_terrastodon_auth_types::AuthenticationSelection;
    use cloud_terrastodon_auth_types::AzureBearerAuthSource;
    use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
    use tokio::sync::mpsc;
    use tokio::sync::watch;
    let cache = WorkCache::temporary()?;
    let store = CloudTerrastodonAccountStore::new(cache.root().join("accounts"))?;
    let initial = Arc::new(CredentialAuthenticationProvider::from_store(store.clone()));
    let (tx, authentication) = watch::channel(initial.clone());
    let (updates, mut received) = mpsc::unbounded_channel();
    let host = WindowChatHost {
        id: cloud_terrastodon_shell::AgentChatThreadId::new(),
        ctx: egui::Context::default(),
        authentication,
        updates,
    };
    tokio::time::timeout(
        std::time::Duration::from_secs(5),
        CancellationToken::new().with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(cache, initial.clone(), scope.clone());
            initial.close_and_drain(&scope).await?;
            let replacement = Arc::new(CredentialAuthenticationProvider::from_store(store));
            let (fresh, ()) = tokio::join!(host.refresh(&executor), async {
                tokio::task::yield_now().await;
                tx.send_replace(replacement);
            });
            fresh?.admit(&AuthenticationSelection::Anonymous)?;
            let request = AgentAccountSignIn::new(
                AzureBearerAuthenticationSelection {
                    account_id: "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa".parse()?,
                    tenant_id: "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb".parse()?,
                    auth_source: AzureBearerAuthSource::AzureCli,
                },
                true,
                true,
            )?;
            for decision in [Ok(()), Err("Another account operation is running.")] {
                let (result, ()) = tokio::join!(host.sign_in(request), async {
                    let Some(super::chat_update::ChatUpdate::SignIn(event)) = received.recv().await
                    else {
                        panic!("Missing sign-in request")
                    };
                    event.started.send(decision).unwrap();
                });
                assert_eq!(
                    result.map_err(|e| e.to_string()),
                    decision.map_err(str::to_owned)
                );
            }
            Ok(())
        }),
    )
    .await?
}

#[test]
fn chat_parity_reopened_draft_displays_its_saved_attachment() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let rules = AgentApprovalStore::new(dir.path().into());
    let store = rules.chats();
    let id = store
        .create("local".parse()?, "Draft".into(), String::new(), User)?
        .chat_id;
    let mut png = std::io::Cursor::new(Vec::new());
    image::DynamicImage::new_rgba8(16, 8).write_to(&mut png, image::ImageFormat::Png)?;
    let mut message = OllamaMessage::new(OllamaMessageRole::User, "draft caption");
    message.images.push(OllamaImage::from_bytes(png.get_ref())?);
    let draft = ChatDraft::new(CallerPrincipal::Human, message);
    store.append(
        id,
        None,
        User,
        ChatChange::Edit(ChatEdit::DraftCreated(draft.clone())),
    )?;
    let reopened = AgentApprovalStore::new(dir.path().into())
        .chats()
        .snapshot(id)?;
    assert!(reopened.queue.is_empty());
    let saved = &reopened.edits.drafts[0];
    assert_eq!(saved.id(), draft.id());
    assert_eq!(saved.message.message.content, "draft caption");
    let ctx = egui::Context::default();
    let mut texture = None;
    for _ in 0..2 {
        let mut output = ctx.run_ui(Default::default(), |ui| {
            let images =
                super::agent_chat_attachment::AgentChatAttachment::thumbnails(ui, &saved.message);
            assert_eq!(images.len(), 1);
            if let Some(id) = texture {
                assert_eq!(images[0].id(), id);
            }
            texture = Some(images[0].id());
            ui.image(&images[0]);
        });
        output.textures_delta.clear();
    }
    assert!(texture.is_some());
    Ok(())
}

fn click(tree: &egui::accesskit::TreeUpdate, label: &str) -> egui::Event {
    let target_node = tree
        .nodes
        .iter()
        .find(|(_, node)| node.label() == Some(label))
        .unwrap_or_else(|| panic!("missing button {label}"))
        .0;
    egui::Event::AccessKitActionRequest(ActionRequest {
        action: Action::Click,
        target_tree: TreeId::ROOT,
        target_node,
        data: None,
    })
}

fn chat_frame(
    ctx: &egui::Context,
    page: &mut DurablePage<'_>,
    snapshot: &Arc<ChatSnapshot>,
    view: ChatView,
    events: Vec<egui::Event>,
) -> egui::accesskit::TreeUpdate {
    let mut output = ctx.run_ui(
        egui::RawInput {
            events,
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1500., 3000.),
            )),
            ..Default::default()
        },
        |ui| {
            assert_eq!(render(page, ui, snapshot.clone(), view).unwrap(), None);
        },
    );
    output.textures_delta.clear();
    output.platform_output.accesskit_update.unwrap()
}

#[tokio::test]
async fn conversation_badges_controls_and_dismissible_error_survive_frames() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let rules = AgentApprovalStore::new(dir.path().into());
    let store = rules.chats();
    let id = store
        .create(
            "local".parse()?,
            "Badges".into(),
            "Use short answers".into(),
            User,
        )?
        .chat_id;
    let mut snapshot = store.snapshot(id)?;
    snapshot.status.paused = true;
    for (index, text) in ["Output withheld by policy", "notice", "complete", "comp"]
        .into_iter()
        .enumerate()
    {
        let mut assistant = OllamaMessage::new(OllamaMessageRole::Assistant, "");
        let proposal = OllamaToolCall {
            id: Some(index.to_string()),
            kind: None,
            function: OllamaToolCallFunction {
                index: 0,
                name: "shell_execute".into(),
                arguments: [("command".into(), ArbitraryJson::from_text("echo complete"))].into(),
            },
        };
        assistant.tool_calls.push(proposal.clone());
        let mut call = ChatToolCall {
            id: ChatCallId::default(),
            proposal,
            turn_started_at_revision: None,
            stages: vec![],
            execution: ChatGate::Approved,
            disclosure: if index == 0 {
                ChatGate::Denied
            } else {
                ChatGate::Allowed
            },
            review: None,
            binding: None,
            dispatched_at: None,
            execution_millis: 1,
            outcome: ChatOutcome::Succeeded("complete".into()),
            withheld_budget: (index == 1).then_some((1, 1)),
            max_share_tokens: None,
            model_reply: None,
        };
        let reply = call.reply(text);
        call.model_reply = Some(reply.clone());
        snapshot
            .messages
            .extend([ChatMessage::new(Agent, assistant), reply]);
        snapshot.calls.push(call);
    }
    let snapshot = Arc::new(snapshot);
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut state = AgentChat::default();
    state.composers.entry(id).or_default().draft = "ready".into();
    ctx.data_mut(|d| {
        d.insert_temp(
            egui::Id::new(("chat-error", id)),
            "Draft save failed".to_owned(),
        )
    });
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let mut page = DurablePage {
                tab: crate::portal_tab_id::PortalTabId(0),
                mods: None,
                agent_chat: &mut state,
                rules: &rules,
                scope: &scope,
                navigation: None,
            };
            let mut frame =
                |events| chat_frame(&ctx, &mut page, &snapshot, ChatView::Conversation, events);
            frame(vec![]);
            let mut tree = frame(vec![]);
            for _ in 0..3 {
                for label in [
                    "Withheld",
                    "Withheld for size (notice only)",
                    "Sent to model",
                    "Shortened for model",
                    "System prompt",
                    "Draft save failed",
                ] {
                    assert!(
                        tree.nodes
                            .iter()
                            .any(|(_, n)| n.value().or(n.label()) == Some(label)),
                        "missing {label}"
                    );
                }
                for button in ["Run", "Step", "Steer"] {
                    assert!(
                        tree.nodes
                            .iter()
                            .any(|(_, n)| n.label() == Some(button) && n.is_disabled()),
                        "{button}"
                    );
                }
                tree = frame(vec![]);
            }
            frame(vec![click(&tree, "Dismiss")]);
            assert!(
                !frame(vec![])
                    .nodes
                    .iter()
                    .any(|(_, n)| n.value().or(n.label()) == Some("Draft save failed"))
            );
            eyre::Ok(())
        })
        .await
}

#[tokio::test]
async fn leaving_drafts_and_closing_tab_release_the_os_lock() -> Result<()> {
    use crate::portal_tab_target::PortalTabTarget;
    use crate::portal_tabs::PortalTabs;
    let dir = tempfile::tempdir()?;
    let rules = AgentApprovalStore::new(dir.path().into());
    let store = rules.chats();
    let id = store
        .create("local".parse()?, "Drafts".into(), String::new(), User)?
        .chat_id;
    let draft = ChatDraft::new(
        CallerPrincipal::Human,
        OllamaMessage::new(OllamaMessageRole::User, "edit me"),
    );
    let message = draft.id();
    store.append(
        id,
        None,
        User,
        ChatChange::Edit(ChatEdit::DraftCreated(draft)),
    )?;
    let snapshot = store.shared_snapshot(id)?;
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let mut tabs = PortalTabs::default();
    tabs.open_kept(PortalTabTarget::Chat {
        id,
        view: ChatView::Drafts,
    });
    let mut state = AgentChat::default();
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let mut page = DurablePage {
                tab: tabs.active_id(),
                mods: None,
                agent_chat: &mut state,
                rules: &rules,
                scope: &scope,
                navigation: None,
            };
            for close in [false, true] {
                let tree = chat_frame(&ctx, &mut page, &snapshot, ChatView::Drafts, vec![]);
                chat_frame(
                    &ctx,
                    &mut page,
                    &snapshot,
                    ChatView::Drafts,
                    vec![click(&tree, "Edit")],
                );
                tokio::time::timeout(std::time::Duration::from_secs(5), async {
                    while ctx
                        .data(|d| {
                            d.get_temp::<u32>(
                                egui::Id::new(("chat-projection", id)).with("writing"),
                            )
                        })
                        .is_some()
                    {
                        tokio::task::yield_now().await;
                    }
                })
                .await?;
                chat_frame(&ctx, &mut page, &snapshot, ChatView::Drafts, vec![]);
                assert!(store.lock_draft(id, message, false).is_err());
                if close {
                    tabs.close(tabs.index_of(page.tab).unwrap());
                    page.agent_chat.retain_visible_editors(&tabs);
                } else {
                    chat_frame(&ctx, &mut page, &snapshot, ChatView::Conversation, vec![]);
                }
                drop(store.lock_draft(id, message, false)?);
            }
            eyre::Ok(())
        })
        .await
}

#[tokio::test]
async fn live_revision_keeps_toolbar_and_last_projection() -> Result<()> {
    use super::durable_chat::invalidate_chat;
    use crate::background_load::Loaded;
    use crate::portal_tab_id::PortalTabId;
    use std::time::Instant;
    let dir = tempfile::tempdir()?;
    let rules = AgentApprovalStore::new(dir.path().into());
    let store = rules.chats();
    let id = store
        .create("local".parse()?, "Live".into(), String::new(), User)?
        .chat_id;
    let mut snapshot = store.snapshot(id)?;
    let ctx = egui::Context::default();
    ctx.enable_accesskit();
    let key = egui::Id::new(("chat-projection", id));
    CancellationToken::new().with_scope(|scope| {
        let mut chat = AgentChat::default();
        let mut page = DurablePage {
            tab: PortalTabId(0),
            mods: None,
            agent_chat: &mut chat,
            rules: &rules,
            scope: &scope,
            navigation: None,
        };
        let frame = |page: &mut DurablePage<'_>, snapshot| {
            let tree = chat_frame(
                &ctx,
                page,
                &Arc::new(snapshot),
                ChatView::Conversation,
                vec![],
            );
            tree.nodes
                .iter()
                .find(|(_, n)| n.label() == Some("Rich"))
                .unwrap()
                .1
                .bounds()
                .unwrap()
                .y0
        };
        let y = frame(&mut page, snapshot.clone());
        ctx.data_mut(|d| {
            let cached: Loaded<ChatSnapshot> = (0, Instant::now(), Ok(Arc::new(snapshot.clone())));
            d.insert_temp(key, cached);
            invalidate_chat(d, key);
            assert!(d.get_temp::<Loaded<ChatSnapshot>>(key).is_some());
            assert_eq!(d.get_temp::<bool>(key.with("stale")), Some(true));
        });
        snapshot.status.revision += 1;
        assert_eq!(frame(&mut page, snapshot), y);
        eyre::Ok(())
    })
}
