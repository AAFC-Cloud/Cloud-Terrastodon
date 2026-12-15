use super::*;
use crate::AgentApprovalStore;
use crate::AgentChatThreadId;
use cloud_terrastodon_azure::ArbitraryJson;
use cloud_terrastodon_cache::WorkCache;
use cloud_terrastodon_execution::AnonymousAuthenticationProvider;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionOrigin::{Agent, User};
use cloud_terrastodon_ollama_types::*;
use eyre::Result;
use std::sync::Arc;
use teamy_cancellation::CancellationToken;

#[test]
fn chat_parity_profile_and_title_are_scoped_to_the_durable_chat() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let rules = AgentApprovalStore::new(dir.path().into());
    let store = rules.chats();
    let id = store
        .create("local".parse()?, "New chat".into(), String::new(), User)?
        .chat_id;
    let expiry = jiff::Timestamp::now() + std::time::Duration::from_secs(900);
    let permit = ChatChange::Permissions {
        profile: crate::CommandProfileId::manual(),
        reads_until: Some(expiry),
    };
    assert!(store.append(id, None, Agent, permit.clone()).is_err());
    store.append(id, None, User, permit)?;
    let chat = rules.chats().snapshot(id)?;
    assert_eq!(chat.policy(&rules)?.reads_until, Some(expiry));
    assert!(rules.load()?.reads_until.is_none());
    store.append(
        id,
        None,
        User,
        ChatChange::Permissions {
            profile: crate::CommandProfileId::built_in_always_ask(),
            reads_until: None,
        },
    )?;
    let chat = store.append(id, None, User, ChatChange::Renamed("Renamed".parse()?))?;
    let policy = chat.policy(&rules)?;
    assert!(policy.settings.force_approval);
    assert!(policy.reads_until.is_none());
    assert_eq!(store.list()?[0].title, "Renamed");
    assert_eq!(store.at(id, Some(2))?.status.title, "New chat");
    Ok(())
}

#[tokio::test]
async fn chat_parity_concrete_input_review_survives_reopen_without_replaying_the_prefix()
-> Result<()> {
    let dir = tempfile::tempdir()?;
    let rules = AgentApprovalStore::new(dir.path().into());
    let store = rules.chats();
    let id = store
        .create("local".parse()?, "Review".into(), String::new(), User)?
        .chat_id;
    store.append(
        id,
        None,
        User,
        ChatChange::Permissions {
            profile: crate::CommandProfileId::built_in_always_ask(),
            reads_until: None,
        },
    )?;
    let call = propose_commands(
        &store,
        id,
        &[
            "echo https://dev.azure.com/example/Example/_apis/wit/workitems/42 | from string as AzureDevOpsWorkItemUrl | select org_id | azdo org show",
        ],
    )?[0];
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            );
            let results = store.session(id)?;
            for _ in 0..3 {
                store
                    .drive(id, &rules, &executor, &results, ChatDriveMode::Step)
                    .await?;
            }
            let ChatState::AwaitingApproval { revision, .. } = store.snapshot(id)?.status.state
            else {
                panic!("{:?}", store.snapshot(id)?.calls)
            };
            let decide = |revision, allow| {
                store.append(
                    id,
                    None,
                    User,
                    ChatChange::Progress(ChatProgress::Decision {
                        call,
                        revision,
                        allow,
                    }),
                )
            };
            decide(revision, true)?;
            store
                .drive(id, &rules, &executor, &results, ChatDriveMode::Step)
                .await?;
            let chat = rules.chats().snapshot(id)?;
            let ChatState::AwaitingApproval {
                revision: bound, ..
            } = chat.status.state
            else {
                panic!("{:?}", chat.calls)
            };
            assert!(decide(revision, true).is_err());
            let record = chat.call(call)?;
            assert!(record.stages[3].review.stage.invocation.contains("example"));
            let review = super::chat_review::ChatReview::new(&executor, &rules, &chat, record)?;
            let (prepared, stages) = review.prepare(&results).await?;
            review.check(&stages)?;
            let crate::shell_execution_plan::ShellExecutionPlan::Pipeline { commands, .. } =
                prepared.execution
            else {
                panic!()
            };
            assert_eq!(commands.len(), 1);
            assert!(chat.clone().visible_to(Agent).call(call)?.binding.is_none());
            let mut changed = stages.clone();
            changed[3].stage.invocation.push_str(" other");
            assert!(review.check(&changed).is_err());
            changed = stages.clone();
            changed[3].stage.canonical_arguments = None;
            assert!(review.check(&changed).is_err());
            store.submit_review(id, call, bound, ChatReviewChoice::Retry, || Ok(()))?;
            for _ in 0..2 {
                store
                    .drive(id, &rules, &executor, &results, ChatDriveMode::Step)
                    .await?;
            }
            let ChatState::AwaitingApproval {
                revision: bound, ..
            } = store.snapshot(id)?.status.state
            else {
                panic!("Retry lost concrete review")
            };
            assert_eq!(
                store
                    .history(id)?
                    .into_iter()
                    .filter(|e| matches!(e.change, ChatChange::Progress(ChatProgress::Dispatched)))
                    .count(),
                1
            );

            assert!(matches!(
                decide(bound, false)?.status.state,
                ChatState::ReviewingOutput(_)
            ));
            Ok(())
        })
        .await
}

fn propose_commands(
    store: &ChatStore,
    id: AgentChatThreadId,
    commands: &[&str],
) -> Result<Vec<ChatCallId>> {
    use ChatProgress as P;
    let user = ChatMessage::new(User, OllamaMessage::new(OllamaMessageRole::User, "test"));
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
    advance(P::Requested(OllamaChatBody {
        model: "local".parse()?,
        messages: vec![user.message],
        tools: ChatStore::tools_for(&crate::AgentApprovalPolicy::default())?,
        stream: true,
        options: None,
    }))?;
    let mut assistant = OllamaMessage::new(OllamaMessageRole::Assistant, "");
    let mut ids = Vec::new();
    for (i, command) in commands.iter().enumerate() {
        ids.push(ChatCallId::default());
        assistant.tool_calls.push(OllamaToolCall {
            id: Some(format!("tool-{i}")),
            kind: None,
            function: OllamaToolCallFunction {
                index: i,
                name: "shell_execute".into(),
                arguments: [("command".into(), ArbitraryJson::from_text(command))].into(),
            },
        });
    }
    advance(P::Generated {
        measurement: None,
        assistant: ChatMessage::new(Agent, assistant),
        ids: ids.clone(),
    })?;
    Ok(ids)
}

#[test]
fn chat_parity_turn_identity_survives_steering_and_context_replacement() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = ChatStore::new(dir.path().into());
    let id = store
        .create("local".parse()?, "Scope".into(), String::new(), User)?
        .chat_id;
    let send = |delivery| {
        let message = ChatMessage::new(
            User,
            OllamaMessage::new(OllamaMessageRole::User, "question"),
        );
        let mid = message.id;
        store.append(
            id,
            None,
            User,
            ChatChange::Enqueued(QueuedMessage { delivery, message }),
        )?;
        Ok::<_, eyre::Report>(mid)
    };
    let first = send(ChatDelivery::Queue)?;
    let chat = store.append(id, None, User, ChatChange::Delivered(first))?;
    let turn = chat.review_scope(ChatCallId::default()).turn_id;
    assert!(turn.is_some());
    send(ChatDelivery::Steer)?;
    let steered = store.append(id, None, Agent, ChatChange::Progress(ChatProgress::Steered))?;
    assert_eq!(steered.review_scope(ChatCallId::default()).turn_id, turn);
    store.append(id, None, User, ChatChange::ReplaceContext(vec![]))?;
    assert_eq!(
        store
            .snapshot(id)?
            .review_scope(ChatCallId::default())
            .turn_id,
        turn
    );
    store.append(
        id,
        None,
        User,
        ChatChange::Progress(ChatProgress::Cancelled),
    )?;
    let cancelled = store.snapshot(id)?;
    let late = store.progress(
        id,
        Some(cancelled.status.revision - 1),
        ChatProgress::Dispatched,
    )?;
    assert!(matches!(late.status.state, ChatState::Cancelled));
    let late = store.progress(id, None, ChatProgress::Failed("late reply".into()))?;
    assert_eq!(late.status.revision, cancelled.status.revision);
    let next = send(ChatDelivery::Queue)?;
    let second = store.append(id, None, User, ChatChange::Delivered(next))?;
    assert_ne!(second.review_scope(ChatCallId::default()).turn_id, turn);
    Ok(())
}

#[test]
fn chat_parity_copy_uses_the_selected_context_and_validates_rewritten_pairs() -> Result<()> {
    use ChatProgress as P;
    use ChatTranscriptMode as Mode;
    let dir = tempfile::tempdir()?;
    let store = ChatStore::new(dir.path().into());
    let id = store
        .create("local".parse()?, "Copy".into(), String::new(), User)?
        .chat_id;
    propose_commands(&store, id, &["echo original"])?;
    let advance = |p| store.append(id, None, Agent, ChatChange::Progress(p));
    advance(P::Validated(vec![]))?;
    advance(P::Execution(ChatGate::Allowed))?;
    advance(P::Dispatched)?;
    advance(P::Finished(ChatOutcome::Succeeded("local-only".into())))?;
    let snapshot = advance(P::Disclosure(ChatGate::Denied))?;
    let old = advance(P::Replied(snapshot.calls[0].reply("model-notice")))?;
    let selected = [old.messages[2].id].into();
    store.append(
        id,
        None,
        User,
        ChatChange::ReplaceContext(old.messages[..1].to_vec()),
    )?;
    let reopened = ChatStore::new(dir.path().into());
    let current = reopened.snapshot(id)?;
    let mut original = reopened.at(id, Some(old.status.revision))?;
    CancellationToken::new().with_scope(|scope| -> Result<()> {
        let copy =
            |chat: &ChatSnapshot, mode, selection| chat.transcript(mode, selection, None, &scope);
        for mode in [
            Mode::Messages,
            Mode::Model,
            Mode::Local,
            Mode::Summaries,
            Mode::Shapes,
        ] {
            assert_eq!(copy(&current, mode, None)?, "## You\n\ntest");
            assert!(copy(&current, mode, Some(&selected))?.is_empty());
        }
        assert_eq!(
            copy(&original, Mode::Local, Some(&selected))?,
            "## Tool\n\nlocal-only"
        );
        assert_eq!(
            copy(&original, Mode::Model, Some(&selected))?,
            "## Tool\n\nmodel-notice"
        );
        assert!(copy(&original, Mode::Shapes, None)?.contains("Shape unavailable"));
        let fresh = crate::ShellToolResults::default();
        fresh.insert_call(
            ChatCallId::default(),
            0,
            cloud_terrastodon_app::CliOutput::facet(14u32),
        )?;
        assert!(
            original
                .transcript(Mode::Shapes, None, Some(&fresh), &scope)?
                .contains("Shape unavailable")
        );
        let live = crate::ShellToolResults::default();
        live.insert_call(
            original.calls[0].id,
            0,
            cloud_terrastodon_app::CliOutput::facet(9u32),
        )?;
        assert!(
            original
                .transcript(Mode::Shapes, None, Some(&live), &scope)?
                .contains("u32")
        );
        assert!(
            !copy(&original.clone().visible_to(Agent), Mode::Local, None)?.contains("local-only")
        );
        let request = reopened.request_json(id, old.status.revision, true)?;
        let without_tools = reopened.request_json(id, old.status.revision, false)?;
        assert!(request.contains("shell_execute") && !without_tools.contains("shell_execute"));
        assert!(!request.contains("model-notice"));
        original.messages[1].message.tool_calls[0]
            .function
            .arguments
            .insert("command".into(), ArbitraryJson::from_text("echo edited"));
        assert!(!copy(&original, Mode::Local, None)?.contains("local-only"));
        original.messages = old.messages;
        original.messages[2].message.content = "edited".into();
        assert!(!copy(&original, Mode::Local, None)?.contains("local-only"));
        Ok(())
    })
}

#[tokio::test]
async fn shell_text_slicing_keeps_large_results_local_when_sharing_is_limited() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let rules = AgentApprovalStore::new(dir.path().into());
    let store = rules.chats();
    let id = store
        .create("local".parse()?, "Chat".into(), String::new(), User)?
        .chat_id;
    let expression = format!(
        "echo {}🌱end | as --max-tokens 30 | chars | limit 100",
        "x".repeat(99)
    );
    let call = propose_commands(&store, id, &[&expression])?[0];
    let results = store.session(id)?;
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            );
            // Stop at the next inference boundary. No model or network is needed.
            for _ in 0..8 {
                match store.snapshot(id)?.status.state {
                    ChatState::AwaitingInference { .. } => break,
                    ChatState::AwaitingApproval { revision, .. }
                    | ChatState::AwaitingDisclosure { revision, .. } => {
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
            let snapshot = store.snapshot(id)?;
            let record = snapshot.call(call)?;
            let ChatOutcome::Succeeded(local) = &record.outcome else {
                panic!(
                    "Expected a successful local tool call, got {:?}",
                    record.outcome
                );
            };
            assert_eq!(record.max_share_tokens, Some(30));
            assert_eq!(record.withheld_budget.map(|b| b.0), Some(30));
            let saved = results.get(0)?;
            assert_eq!(saved.peek_facet().unwrap().into_list_like()?.len(), 100);
            let sent = &record.model_reply.as_ref().unwrap().message.content;
            assert!(matches!(
                record.disclosure,
                ChatGate::Approved | ChatGate::Allowed
            ));
            assert!(sent.len() < local.len());
            assert!(local.contains('🌱'));
            assert!(!sent.contains('🌱'));
            assert!(!sent.contains("xxx") && !sent.contains("\"x\""));
            assert!(sent.contains("30 tokens"));
            assert!(sent.contains("tool-result show 0 | shape"));
            assert!(sent.contains("tool-result show 0 | limit 3"));
            for command in [
                "tool-result show 0 | shape",
                "tool-result show 0 | limit 3 | as json",
            ] {
                let output = command
                    .parse::<crate::CloudTerrastodonShellExpression>()?
                    .prepare_read_only(&executor, Some(&results))
                    .await?
                    .invoke(&executor)
                    .await?;
                assert!(output.has_value());
            }
            assert_eq!(
                store
                    .history(id)?
                    .iter()
                    .filter(|e| matches!(e.change, ChatChange::Progress(ChatProgress::Dispatched)))
                    .count(),
                1
            );
            let mut denied = record.clone();
            denied.disclosure = ChatGate::Denied;
            assert_eq!(
                denied.model_text(&results, 0, false)?,
                "Output withheld by policy"
            );
            let expired = record.model_text(&crate::ShellToolResults::default(), 0, true)?;
            assert!(!expired.contains("tool-result show"));
            assert!(expired.contains("unavailable"));
            let live = crate::ShellToolResults::default();
            live.insert_call(
                record.id,
                17,
                cloud_terrastodon_app::CliOutput::facet("🌱".repeat(1000)),
            )?;
            let mut long_text = record.clone();
            long_text.outcome = ChatOutcome::Succeeded("🌱".repeat(1000));
            let notice = long_text.model_text(&live, 0, true)?;
            assert!(notice.contains("tool-result show 17 | substring --start 0 --length 100"));
            assert!(!notice.contains('🌱'));
            let sample = "tool-result show 17 | substring --start 0 --length 100"
                .parse::<crate::CloudTerrastodonShellExpression>()?
                .prepare_read_only(&executor, Some(&live))
                .await?
                .invoke(&executor)
                .await?;
            assert_eq!(
                sample.peek_facet().unwrap().as_str(),
                Some("🌱".repeat(100).as_str())
            );
            Ok(())
        })
        .await
}

#[test]
fn chat_parity_limits_resolve_model_overrides_and_charge_previous_batch_replies() -> Result<()> {
    use ChatProgress as P;
    let dir = tempfile::tempdir()?;
    let store = ChatStore::new(dir.path().into());
    let id = store
        .create("local".parse()?, "Budget".into(), String::new(), User)?
        .chat_id;
    propose_commands(&store, id, &["echo first", "echo second"])?;
    let mut policy = crate::AgentApprovalPolicy::default();
    policy.settings.unknown_context_tokens = 50;
    policy.settings.max_result_tokens = 90;
    let first = store.snapshot(id)?;
    let previous = store.append(
        id,
        None,
        User,
        ChatChange::Limits(ChatLimits {
            context_tokens: None,
            share_tokens: Some(42),
        }),
    )?;
    let mut events = store.history(id)?;
    for event in &mut events {
        event.schema_version = 2;
    }
    assert_eq!(
        ChatSnapshot::replay(&events)?.limits.share_tokens,
        previous.limits.share_tokens
    );
    store.append(id, None, User, ChatChange::Limits(ChatLimits::default()))?;
    assert_eq!(store.snapshot(id)?.limits.share_tokens, None);
    let before = first.usage_with_policy(None, &policy)?;
    assert_eq!(before.effective_share_tokens, 50);
    let advance = |p| store.append(id, None, Agent, ChatChange::Progress(p));
    advance(P::Validated(vec![]))?;
    advance(P::Execution(ChatGate::Allowed))?;
    advance(P::Dispatched)?;
    advance(P::Finished(ChatOutcome::Succeeded("first".into())))?;
    advance(P::Disclosure(ChatGate::Allowed))?;
    let mut second = advance(P::Replied(first.calls[0].reply("first")))?;
    let remaining = second.usage_with_policy(None, &policy)?;
    assert!(remaining.batch_reply_tokens > 0);
    assert_eq!(
        remaining.effective_share_tokens,
        50 - remaining.batch_reply_tokens
    );
    policy.set_model_defaults(
        "local",
        crate::AgentModelDefaults {
            context_tokens: Some(8192),
            max_result_tokens: Some(36),
        },
    );
    let body = ChatStore::request_body(&second, second.status.model.clone(), &policy)?;
    assert_eq!(body.options.unwrap().num_ctx, Some(8192));
    assert_eq!(
        second
            .usage_with_policy(None, &policy)?
            .effective_share_tokens,
        36
    );
    second.limits.context_tokens = Some(32768);
    second.limits.share_tokens = Some(100);
    second.measurement.prompt_tokens = Some(31680);
    second.measurement.generated_tokens = Some(20);
    let usage = second.usage_with_policy(None, &policy)?;
    assert_eq!(usage.response_reserve, 1024);
    assert_eq!(
        usage.effective_share_tokens,
        44 - remaining.batch_reply_tokens
    );
    second.measurement.prompt_tokens = Some(32768);
    assert_eq!(
        second
            .usage_with_policy(None, &policy)?
            .effective_share_tokens,
        0
    );
    Ok(())
}

#[test]
fn durable_review_replays_only_complete_batches_and_rejects_stale_or_agent_decisions() -> Result<()>
{
    use ChatProgress as P;
    let dir = tempfile::tempdir()?;
    let store = ChatStore::new(dir.path().into());
    let id = store
        .create("local".parse()?, "Chat".into(), String::new(), User)?
        .chat_id;
    let owner = store.claim(id)?;
    assert!(store.claim(id).is_err());
    assert!(store.try_claim(id)?.is_none());
    let ids = propose_commands(&store, id, &["help list --short"; 3])?;
    let advance = |p| store.append(id, None, Agent, ChatChange::Progress(p));
    let replacement = P::Replaced {
        call: ids[0],
        expression: "help select".into(),
    };
    let changed = advance(replacement.clone())?;
    assert_eq!(changed.call(ids[0])?.expression()?, "help select");
    assert_eq!(
        changed.batch.unwrap().message.tool_calls[0],
        changed.calls[0].proposal
    );
    let rev = advance(P::Validated(vec![]))?.status.revision + 1;
    assert!(advance(replacement).is_err());
    advance(P::Execution(ChatGate::Pending { revision: rev }))?;
    drop(owner);
    let reopened = ChatStore::new(dir.path().into());
    let _new_owner = reopened.claim(id)?;
    let decide = |revision| P::Decision {
        call: ids[0],
        revision,
        allow: true,
    };
    assert!(advance(decide(rev)).is_err());
    assert!(
        reopened
            .append(id, None, User, ChatChange::Progress(decide(rev + 1)))
            .is_err()
    );
    let run = ChatReviewChoice::Run {
        sharing: crate::AgentApprovalRule::Ask,
        deferred: vec![],
        granted: vec![],
    };
    assert!(
        advance(P::Review {
            call: ids[0],
            revision: rev,
            choice: run.clone()
        })
        .is_err()
    );
    for (call, revision, choice) in [
        (ids[0], rev + 1, run.clone()),
        (ids[1], rev, run.clone()),
        (ids[0], rev, ChatReviewChoice::Share),
    ] {
        assert!(
            reopened
                .submit_review(id, call, revision, choice, || panic!(
                    "stale or invalid click saved a permit"
                ))
                .is_err()
        );
    }
    let mut grants = 0;
    reopened.submit_review(id, ids[0], rev, run.clone(), || {
        grants += 1;
        Ok(())
    })?;
    assert!(
        reopened
            .submit_review(id, ids[0], rev, run, || panic!("duplicate grant"))
            .is_err()
    );
    assert_eq!(grants, 1);
    assert!(matches!(
        store.snapshot(id)?.calls[0].review,
        Some(ChatReviewChoice::Run {
            sharing: crate::AgentApprovalRule::Ask,
            ..
        })
    ));
    assert!(advance(decide(rev)).is_err());
    let mut interrupted = advance(P::Dispatched)?;
    let mut event = store.history(id)?.pop().unwrap();
    event.revision += 1;
    event.change = ChatChange::Progress(P::Interrupted);
    interrupted.advance(&P::Interrupted, &event)?;
    assert!(matches!(interrupted.status.state, ChatState::Interrupted));
    assert!(matches!(
        interrupted.calls[0].outcome,
        ChatOutcome::Interrupted
    ));
    assert!(interrupted.advance(&P::Dispatched, &event).is_err());
    assert!(
        interrupted
            .advance(&P::Finished(ChatOutcome::Succeeded("late".into())), &event)
            .is_err()
    );
    assert!(advance(P::Dispatched).is_err());
    advance(P::Finished(ChatOutcome::Succeeded("private".to_owned())))?;
    let disclosure = rev + 4;
    advance(P::Disclosure(ChatGate::Pending {
        revision: disclosure,
    }))?;
    let snapshot = store.append(
        id,
        None,
        User,
        ChatChange::Progress(P::Decision {
            call: ids[0],
            revision: disclosure,
            allow: false,
        }),
    )?;
    assert_eq!(snapshot.last_change, "Result withheld");
    let past = store.at(id, Some(disclosure))?;
    assert_eq!(past.last_change, "Sharing approval requested");
    assert!(matches!(
        past.status.state,
        ChatState::AwaitingDisclosure { .. }
    ));
    let reply = snapshot.calls[0].reply("withheld");
    let mut incomplete = advance(P::Replied(reply))?;
    assert_eq!(incomplete.messages.len(), 1);
    let complete = advance(incomplete.supersede()?)?;
    assert_eq!(complete.messages.len(), 5);
    assert_eq!(complete.messages[2].message.content, "withheld");
    assert!(
        matches!(&complete.clone().visible_to(Agent).calls[0].outcome, ChatOutcome::Succeeded(s) if s == "withheld")
    );
    assert!(
        matches!(&complete.clone().visible_to(User).calls[0].outcome, ChatOutcome::Succeeded(s) if s == "private")
    );
    assert!(
        complete.calls[1..]
            .iter()
            .all(|c| matches!(c.outcome, ChatOutcome::Superseded))
    );
    assert_eq!(
        store
            .history(id)?
            .iter()
            .filter(|e| matches!(e.change, ChatChange::Progress(P::Dispatched)))
            .count(),
        1
    );
    assert_eq!(store.at(id, Some(rev))?.messages.len(), 1);
    assert!(matches!(
        complete.status.state,
        ChatState::AwaitingInference { .. }
    ));
    Ok(())
}

#[tokio::test]
async fn parse_rejection_only_waits_for_disclosure_under_forced_review() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let rules = AgentApprovalStore::new(dir.path().into());
    let store = rules.chats();
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            );
            for forced in [false, true] {
                let id = store
                    .create("local".parse()?, "Parse error".into(), String::new(), User)?
                    .chat_id;
                if forced {
                    store.append(
                        id,
                        None,
                        User,
                        ChatChange::Permissions {
                            profile: crate::CommandProfileId::built_in_always_ask(),
                            reads_until: None,
                        },
                    )?;
                }
                propose_commands(&store, id, &["help list --short | find -v test"])?;
                let results = store.session(id)?;
                for _ in 0..2 {
                    store
                        .drive(id, &rules, &executor, &results, ChatDriveMode::Step)
                        .await?;
                }
                let snapshot = store.snapshot(id)?;
                assert!(matches!(
                    &snapshot.calls[0].outcome,
                    ChatOutcome::Rejected(reason) if reason.contains("Parsing shell stage 2")
                ));
                if forced {
                    assert!(matches!(
                        snapshot.status.state,
                        ChatState::AwaitingDisclosure { .. }
                    ));
                } else {
                    assert!(matches!(snapshot.status.state, ChatState::Replying(_)));
                }
            }
            Ok(())
        })
        .await
}

#[tokio::test]
async fn chat_parity_forced_approval_reviews_the_tool_command_and_result_separately() -> Result<()>
{
    let dir = tempfile::tempdir()?;
    let rules = AgentApprovalStore::new(dir.path().into());
    let store = rules.chats();
    let id = store
        .create("local".parse()?, "Review".into(), String::new(), User)?
        .chat_id;
    store.append(
        id,
        None,
        User,
        ChatChange::Permissions {
            profile: crate::CommandProfileId::built_in_always_ask(),
            reads_until: None,
        },
    )?;
    let call = propose_commands(&store, id, &["echo private"])?[0];
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            );
            let results = store.session(id)?;
            for _ in 0..2 {
                store
                    .drive(id, &rules, &executor, &results, ChatDriveMode::Step)
                    .await?;
            }
            let ChatState::AwaitingApproval { revision, .. } = store.snapshot(id)?.status.state
            else {
                panic!()
            };
            store.submit_review(
                id,
                call,
                revision,
                ChatReviewChoice::Run {
                    granted: vec![],
                    deferred: vec![0],
                    sharing: crate::AgentApprovalRule::Allow,
                },
                || Ok(()),
            )?;
            // A notebook driving this chat already has a policy against the same log.
            let log = cloud_terrastodon_execution::OperationAuthorizationDecisionLog::open_shared(
                rules.decision_log_path(),
            )?;
            let executor =
                executor.with_authorization_policy(Arc::new(crate::CommandProfilePolicy::new(
                    crate::CommandProfile::strict_ask()?,
                    Vec::new(),
                    log.clone(),
                )));
            for _ in 0..2 {
                store
                    .drive(id, &rules, &executor, &results, ChatDriveMode::Step)
                    .await?;
            }
            let reopened = AgentApprovalStore::new(dir.path().into()).chats();
            let ChatState::AwaitingDisclosure { revision, .. } =
                reopened.snapshot(id)?.status.state
            else {
                panic!()
            };
            reopened.submit_review(
                id,
                call,
                revision,
                ChatReviewChoice::Deny {
                    reason: Some("local only".into()),
                    stop: false,
                },
                || Ok(()),
            )?;
            reopened
                .drive(id, &rules, &executor, &results, ChatDriveMode::Step)
                .await?;
            let chat = store.snapshot(id)?;
            let c = chat.call(call)?;
            assert!(
                c.local_text().unwrap().contains("private"),
                "{:?}",
                c.outcome
            );
            assert_eq!(
                c.model_reply.as_ref().unwrap().message.content,
                "Output withheld: local only"
            );
            assert_eq!(
                store
                    .history(id)?
                    .into_iter()
                    .filter(|e| matches!(e.change, ChatChange::Progress(ChatProgress::Dispatched)))
                    .count(),
                1
            );
            Ok(())
        })
        .await
}
