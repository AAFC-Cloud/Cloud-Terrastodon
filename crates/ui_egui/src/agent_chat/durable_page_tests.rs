use super::agent_chat::AgentChat;
use super::durable_chat::render;
use super::durable_page::DurablePage;
use crate::chat_view::ChatView;
use cloud_terrastodon_azure::ArbitraryJson;
use cloud_terrastodon_cache::WorkCache;
use cloud_terrastodon_execution::{
    AnonymousAuthenticationProvider, CloudTerrastodonExecutor,
    ExecutionOrigin::{Agent, User},
};
use cloud_terrastodon_ollama_types::*;
use cloud_terrastodon_shell::{AgentApprovalStore, NotebookId, agent_chat::*};
use eframe::egui::{
    self,
    accesskit::{Action, ActionRequest, TreeId},
};
use eyre::Result;
use std::sync::Arc;
use teamy_cancellation::CancellationToken;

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
            let mut chat = AgentChat::default();
            let reopened = AgentApprovalStore::new(dir.path().into());
            let ctx = egui::Context::default();
            ctx.enable_accesskit();
            let mut frame = |view, events| {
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
                        let mut page = DurablePage {
                            agent_chat: &mut chat,
                            rules: &reopened,
                            scope: executor.cancellation(),
                            navigation: None,
                        };
                        run = render(&mut page, ui, id, view).unwrap();
                    },
                );
                output.textures_delta.clear();
                (output.platform_output, run)
            };
            assert_eq!(frame(ChatView::History, vec![]).1, None);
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
                        ChatState::AwaitingApproval { call, revision }
                        | ChatState::AwaitingDisclosure { call, revision } => {
                            store.append(
                                id,
                                None,
                                User,
                                ChatChange::Progress(ChatProgress::Decision {
                                    call,
                                    revision,
                                    allow: true,
                                }),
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
