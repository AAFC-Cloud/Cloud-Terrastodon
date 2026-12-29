use super::*;
use crate::AgentApprovalStore;
use crate::AgentChatThreadId;
use cloud_terrastodon_azure::ArbitraryJson;
use cloud_terrastodon_cache::WorkCache;
use cloud_terrastodon_execution::AnonymousAuthenticationProvider;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionOrigin::Agent;
use cloud_terrastodon_execution::ExecutionOrigin::User;
use cloud_terrastodon_ollama_types::*;
use eyre::Result;
use std::sync::Arc;
use teamy_cancellation::CancellationToken;

fn approve_pending_once(
    store: &ChatStore,
    rules: &AgentApprovalStore,
    id: AgentChatThreadId,
    call: ChatCallId,
    revision: u64,
    deferred: Vec<usize>,
    sharing: crate::AgentApprovalRule,
) -> Result<()> {
    use cloud_terrastodon_execution::CallerPrincipal;
    use cloud_terrastodon_execution::OperationAuthorizationDecisionLog;
    use cloud_terrastodon_execution::ReviewResponseDraft;
    let chat = store.snapshot(id)?;
    let record = chat.call(call)?;
    let scope = chat.review_scope(call);
    let mut submission = crate::ReviewSubmission::chat(id, call, revision, CallerPrincipal::Human);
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
            ReviewResponseDraft::allow_once(&req)?,
            vec![],
            None,
        )?;
    }
    let mut choice = submission.choice(sharing)?;
    if let ChatReviewChoice::Run {
        deferred: ref mut target,
        ..
    } = choice
    {
        *target = deferred;
    }
    let log = OperationAuthorizationDecisionLog::open_shared(rules.decision_log_path())?;
    store.submit_review(id, call, revision, choice, || {
        submission.submit(&log, Some(rules))
    })?;
    Ok(())
}

#[tokio::test]
async fn context_meter_preserves_active_and_native_windows() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let rules = AgentApprovalStore::new(dir.path().into());
    let store = rules.chats();
    let id = store
        .create("local".parse()?, "Meter".into(), String::new(), User)?
        .chat_id;
    assert!(!store.snapshot(id)?.limits.auto_meter);
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            );
            let run = async |source: String| {
                source
                    .parse::<crate::CloudTerrastodonShellExpression>()?
                    .prepare(&executor)
                    .await?
                    .invoke_with_rule_store(&executor, &rules)
                    .await
            };
            run(format!(
                "agent chat context auto-meter {id} --enabled true --threshold-percent 72"
            ))
            .await?;
            let output = run(format!("agent chat context usage {id}")).await?;
            let usage = output.peek_facet().unwrap().get::<ChatUsage>()?;
            assert_eq!(usage.limits.threshold_percent, Some(72));
            assert!(usage.limits.auto_meter);
            eyre::Ok(())
        })
        .await?;
    let mut chat = rules.chats().snapshot(id)?;
    assert!(chat.limits.auto_meter);
    assert_eq!(chat.limits.threshold_percent, Some(72));
    chat.measurement.loaded_context = Some(4096);
    chat.measurement.model_maximum = Some(131072);
    chat.limits.context_tokens = Some(8192);
    let usage = chat.usage(None)?;
    assert_eq!(usage.context_window_tokens, Some(4096));
    assert_eq!(usage.model_maximum_tokens, Some(131072));
    let reminder = |chat: &ChatSnapshot| -> Result<bool> {
        let body = ChatStore::request_body(chat, "local".parse()?, &rules.load()?)?;
        Ok(body.messages[0].content.contains("Estimated context usage"))
    };
    chat.measurement.loaded_context = Some(1);
    assert!(reminder(&chat)?);
    chat.limits.auto_meter = false;
    assert!(!reminder(&chat)?);
    assert_eq!(
        usage.estimated_remaining,
        Some(4096_u64.saturating_sub(usage.used_tokens))
    );
    Ok(())
}
#[tokio::test]
async fn executor_cancellation_ends_inference_and_execution_without_disclosure() -> Result<()> {
    use ChatProgress as P;
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let dir = tempfile::tempdir()?;
            let store = ChatStore::new(dir.path().into());
            let id = store
                .create("local".parse()?, "Test".into(), String::new(), User)?
                .chat_id;
            let call = propose_commands(&store, id, &["echo test"])?[0];
            let advance = |p| store.append(id, None, Agent, ChatChange::Progress(p));
            advance(P::Validated(vec![]))?;
            advance(P::Execution(ChatGate::Allowed))?;
            advance(P::Dispatched)?;
            let error = CancellationToken::new()
                .with_async_scope(async |child| {
                    child.request_cancel("cancelled tool");
                    let error = eyre::Report::from(child.bail_if_cancelled().unwrap_err())
                        .wrap_err("tool stopped");
                    let stopped = advance(P::cancellation(&child, None).unwrap())?;
                    assert!(matches!(stopped.status.state, ChatState::Cancelled));
                    assert!(matches!(
                        stopped.call(call)?.outcome,
                        ChatOutcome::Interrupted
                    ));
                    eyre::Ok(error)
                })
                .await?;
            let mut inferring = ChatSnapshot::replay(&store.history(id)?[..4])?;
            assert!(matches!(inferring.status.state, ChatState::Inferring));
            let mut event = store.history(id)?[4].clone();
            event.change = ChatChange::Progress(P::cancellation(&scope, Some(&error)).unwrap());
            inferring.apply(&event)?;
            assert!(matches!(inferring.status.state, ChatState::Cancelled));
            eyre::Ok(())
        })
        .await
}
#[test]
fn approved_max_tokens_can_raise_the_default_only_to_headroom() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = ChatStore::new(dir.path().into());
    let id = store
        .create("local".parse()?, "Test".into(), String::new(), User)?
        .chat_id;
    let chat = store.append(
        id,
        None,
        User,
        ChatChange::Limits(ChatLimits {
            context_tokens: Some(100000),
            share_tokens: Some(4096),
            ..Default::default()
        }),
    )?;
    let usage = chat.usage(None)?;
    assert_eq!(usage.share_allowance(None), 4096);
    assert_eq!(usage.share_allowance(Some(50000)), 50000);
    assert_eq!(usage.share_allowance(Some(u64::MAX)), usage.headroom_tokens);
    Ok(())
}

#[test]
fn rejection_and_denial_reasons_stay_out_of_agent_history() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let store = ChatStore::new(dir.path().into());
    let id = store
        .create("local".parse()?, "Test".into(), String::new(), User)?
        .chat_id;
    let mut event = store.history(id)?.remove(0);
    for progress in [
        ChatProgress::Rejected("private text".into()),
        ChatProgress::Review {
            call: Default::default(),
            revision: 1,
            choice: ChatReviewChoice::Deny {
                reason: Some("private text".into()),
                stop: false,
            },
            reviewer: None,
        },
    ] {
        event.change = ChatChange::Progress(progress);
        assert!(facet_json::to_string(&event.clone().visible_to(User))?.contains("private text"));
        assert!(!facet_json::to_string(&event.clone().visible_to(Agent))?.contains("private text"));
    }
    Ok(())
}

#[tokio::test]
async fn only_active_call_can_defer_and_steering_audits_supersession() -> Result<()> {
    use ChatProgress as P;
    let dir = tempfile::tempdir()?;
    let store = ChatStore::new(dir.path().into());
    let id = store
        .create("local".parse()?, "Test".into(), String::new(), User)?
        .chat_id;
    let call = propose_commands(&store, id, &["echo test"])?[0];
    let advance = |p| store.append(id, None, Agent, ChatChange::Progress(p));
    advance(P::Validated(vec![]))?;
    advance(P::Execution(ChatGate::Allowed))?;
    let executing = advance(P::Dispatched)?;
    let commit = || store.append(id, None, Agent, ChatChange::ReplaceContext(vec![]));
    assert!(commit().is_err());
    let scoped = |cid| {
        super::chat_event::CALLER.scope(Some(executing.review_scope(cid)), async { commit() })
    };
    assert!(scoped(ChatCallId::default()).await.is_err());
    assert!(scoped(call).await?.replacement.is_some());
    let steer = ChatMessage::new(
        User,
        OllamaMessage::new(OllamaMessageRole::User, "change course"),
    );
    let steered = store.append(
        id,
        None,
        User,
        ChatChange::Enqueued(QueuedMessage {
            delivery: ChatDelivery::Steer,
            message: steer.clone(),
        }),
    )?;
    assert!(steered.replacement.is_none());
    assert!(store.history(id)?.last().unwrap().context_commit_superseded);
    advance(P::Finished(ChatOutcome::Succeeded("ok".into())))?;
    advance(P::Disclosure(ChatGate::Allowed))?;
    advance(P::Replied(executing.call(call)?.reply("ok")))?;
    let next = advance(P::Steered)?;
    assert_eq!(next.messages.last().unwrap().id, steer.id);
    assert_eq!(next.messages.len(), 4);
    Ok(())
}

#[test]
fn interrupted_and_failed_tool_turns_close_before_next_user() -> Result<()> {
    use ChatProgress as P;
    for stop in [P::Cancelled, P::Interrupted, P::Failed("no reply".into())] {
        let dir = tempfile::tempdir()?;
        let store = ChatStore::new(dir.path().into());
        let id = store
            .create("local".parse()?, "Test".into(), String::new(), User)?
            .chat_id;
        let call = propose_commands(&store, id, &["echo test"])?[0];
        let advance = |p| store.append(id, None, Agent, ChatChange::Progress(p));
        advance(P::Validated(vec![]))?;
        advance(P::Execution(ChatGate::Allowed))?;
        let executing = advance(P::Dispatched)?;
        advance(P::Finished(ChatOutcome::Succeeded("ok".into())))?;
        advance(P::Disclosure(ChatGate::Allowed))?;
        let published = advance(P::Replied(executing.call(call)?.reply("ok")))?;
        advance(P::Requested(OllamaChatBody {
            model: "local".parse()?,
            messages: published.messages.into_iter().map(|m| m.message).collect(),
            tools: vec![],
            stream: true,
            options: None,
        }))?;
        for thinking in [None, Some("thinking".into())] {
            let mut msg = OllamaMessage::new(OllamaMessageRole::Assistant, " ");
            msg.thinking = thinking;
            assert!(
                advance(P::Generated {
                    assistant: ChatMessage::new(Agent, msg),
                    ids: vec![],
                    measurement: None
                })
                .is_err()
            );
        }
        let stopped = advance(stop)?;
        let last = stopped.messages.last().unwrap();
        assert_eq!(last.message.role, OllamaMessageRole::Assistant);
        assert!(!last.message.content.is_empty());
        assert_eq!(
            ChatSnapshot::replay(&store.history(id)?)?
                .messages
                .last()
                .unwrap()
                .id,
            last.id
        );
    }
    Ok(())
}
#[tokio::test]
async fn chat_parity_profile_and_title_are_scoped_to_the_durable_chat() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let rules = AgentApprovalStore::new(dir.path().into());
    let store = rules.chats();
    let id = store
        .create("local".parse()?, "New chat".into(), String::new(), User)?
        .chat_id;
    let custom = crate::CommandProfileId::new("project")?;
    rules.create_profile(custom.clone(), None)?;
    let permit = ChatChange::Permissions {
        profile: custom.clone(),
    };
    assert!(store.append(id, None, Agent, permit.clone()).is_err());
    store.append(id, None, User, permit)?;
    let chat = rules.chats().snapshot(id)?;
    assert_eq!(chat.policy(&rules)?.active_profile_id(), &custom);
    assert_ne!(rules.load()?.active_profile_id(), &custom);
    store.append(
        id,
        None,
        User,
        ChatChange::Permissions {
            profile: crate::CommandProfileId::default(),
        },
    )?;
    let chat = store.append(id, None, User, ChatChange::Renamed("Renamed".parse()?))?;
    let policy = chat.policy(&rules)?;
    assert_eq!(
        policy.active_profile_id(),
        rules.load()?.active_profile_id()
    );
    assert_eq!(store.list()?[0].title, "Renamed");
    assert_eq!(store.at(id, Some(2))?.status.title, "New chat");
    // Fork the earlier, pinned revision after the parent has switched back.
    let child = super::AgentChatForkCreateArgs {
        chat_id: id,
        revision: Some(2),
        title: None,
        copy_variable: Vec::new(),
    }
    .invoke(&rules, User, None, None)
    .await?;
    let status = child.peek_facet().unwrap().get::<super::ChatStatus>()?;
    assert_eq!(status.profile, custom);
    assert_eq!(
        rules.chats().snapshot(status.chat_id)?.status.profile,
        custom
    );
    assert!(rules.chats().snapshot(id)?.status.profile.follows_active());
    Ok(())
}

#[tokio::test]
async fn deferred_method_keeps_the_typed_receiver_and_checks_disclosure_after_resuming()
-> Result<()> {
    use crate::RulePhase;
    use cloud_terrastodon_app::CliOutput;
    use cloud_terrastodon_registry::Effect;
    use cloud_terrastodon_registry::TransitiveActionSubspaceSnapshot;
    for (automatic, deny_execution) in [(true, false), (false, false), (true, true)] {
        let directory = tempfile::tempdir()?;
        let rules = AgentApprovalStore::new(directory.path().to_owned());
        if automatic {
            rules.enable_test_reads()?;
        }
        let store = rules.chats();
        let id = store
            .create("local".parse()?, "Method".into(), String::new(), User)?
            .chat_id;
        let results = store.session(id)?;
        results.variables.lock().await.set(
            "plans",
            CliOutput::facet(vec![TransitiveActionSubspaceSnapshot {
                operation: "fixture-only-input".into(),
                subspace: "default".into(),
                direct_effects: vec![Effect::Read],
                children: vec![],
            }]),
        )?;
        let call = propose_commands(&store, id, &["$plans | select 0 | call read_only"])?[0];
        let method = format!(
            "{}::read_only",
            std::any::type_name::<TransitiveActionSubspaceSnapshot>()
        );
        let rule = if deny_execution {
            format!(
                r#"if {{ $request.subspace_snapshot.children[0].operation | is '"{method}"' }} {{ deny --reason "private method" }}"#
            )
        } else {
            format!(
                r#"if {{ $request | is ResultDisclosure }} {{ if {{ $request.subspace_snapshot.children[0].operation | is '"{method}"' }} {{ deny --reason "private method" }} }}"#
            )
        };
        let record = rules.propose_rule(&Default::default(), None, rule.parse()?, None)?;
        rules.review_rule(&record.id, record.current.revision, true)?;
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                );
                let mut prompts = 0;
                for _ in 0..14 {
                    let chat = store.snapshot(id)?;
                    match chat.status.state {
                        ChatState::AwaitingApproval { revision, .. } => {
                            assert!(!automatic, "unnecessary prompt: {:?}", chat.calls);
                            prompts += 1;
                            if let Some(binding) = &chat.call(call)?.binding {
                                assert_eq!(binding.index, 2);
                                assert_eq!(binding.stage.effects.children[0].operation, method);
                                // Resumption must not need the variable or run the prefix twice.
                                results.variables.lock().await.unset("plans");
                            }
                            approve_pending_once(
                                &store,
                                &rules,
                                id,
                                call,
                                revision,
                                vec![],
                                crate::AgentApprovalRule::Allow,
                            )?;
                        }
                        ChatState::Replying(_) => break,
                        ChatState::Proposed(_)
                        | ChatState::Validated(_)
                        | ChatState::Ready(_)
                        | ChatState::ReviewingOutput(_) => {
                            store
                                .drive(id, &rules, &executor, &results, ChatDriveMode::Step)
                                .await?;
                        }
                        _ => panic!(
                            "unexpected state {:?} for {:?}",
                            chat.status.state, chat.calls
                        ),
                    }
                }
                let chat = store.snapshot(id)?;
                let record = chat.call(call)?;
                if deny_execution {
                    assert_eq!(record.execution, ChatGate::Denied);
                    assert!(matches!(&record.outcome, ChatOutcome::Rejected(message) if message.contains("private method")));
                    assert!(results.for_call(call)?.is_none());
                } else {
                    assert!(matches!(record.outcome, ChatOutcome::Succeeded(_)), "{:?}", record.outcome);
                    let (_, result) = results.for_call(call)?.unwrap();
                    assert!(*result.peek_facet().unwrap().get::<bool>()?);
                }
                assert_eq!(prompts, if automatic { 0 } else { 2 });
                assert_eq!(record.disclosure, ChatGate::Denied);
                assert_eq!(record.stages[2].effects.children[0].operation, method);
                let history = rules.history().recent(None)?;
                for phase in [RulePhase::Admission, RulePhase::Disclosure] {
                    assert!(history.iter().any(
                        |entry| entry.phase == phase && entry.method.as_ref() == Some(&method)
                    ));
                }
                assert!(!facet_json::to_string(&history)?.contains("fixture-only-input"));
                eyre::Ok(())
            })
            .await?;
    }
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
            profile: crate::CommandProfileId::default(),
        },
    )?;
    let call = propose_commands(
        &store,
        id,
        &[
            "echo https://dev.azure.com/example/Example/_apis/wit/workitems/42 | hide | from string as AzureDevOpsWorkItemUrl | select org_id | azdo org show",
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
            let decide = |revision, allow| -> Result<ChatSnapshot> {
                if allow {
                    approve_pending_once(
                        &store,
                        &rules,
                        id,
                        call,
                        revision,
                        vec![],
                        crate::AgentApprovalRule::Allow,
                    )?;
                    store.snapshot(id)
                } else {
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
                }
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
            assert!(record.stages[4].review.stage.invocation.contains("example"));
            let review =
                super::chat_review::ChatReview::new(&executor, &rules, &chat, record, &results)?;
            let (prepared, stages) = review.prepare().await?;
            review.check(&stages)?;
            assert!(stages[4].stage.lineage().has_hidden_content());
            let mut expired = record.binding.clone().unwrap();
            expired.host_instance_id = Some("prior".into());
            expired.pipeline_resource = Some(cloud_terrastodon_execution::ResourceDescriptor {
                id: "x".into(),
                kind: cloud_terrastodon_execution::ResourceKind::LiveFileHandle,
                owner: cloud_terrastodon_execution::CallerPrincipal::Human,
                live_handle_id: Some(Default::default()),
                generation: 1,
                rights: vec![],
                required_rights: vec![],
                revoked: false,
                label: None,
            });
            let mut replay = review.prepare().await?.0;
            assert!(
                expired
                    .resume(&mut replay, &executor, &results, &rules)
                    .await
                    .unwrap_err()
                    .to_string()
                    .contains("restart")
            );
            let crate::shell_execution_plan::ShellExecutionPlan::Pipeline { commands, .. } =
                prepared.execution
            else {
                panic!()
            };
            assert_eq!(commands.len(), 1);
            assert!(chat.clone().visible_to(Agent).call(call)?.binding.is_none());
            let mut changed = stages.clone();
            changed[4].stage.invocation.push_str(" other");
            assert!(review.check(&changed).is_err());
            changed = stages.clone();
            changed[4].stage.run_as = Some(crate::ShellRunAs::Agent);
            assert!(review.check(&changed).is_err());
            changed = stages.clone();
            changed[4]
                .stage
                .pipeline_input
                .as_mut()
                .unwrap()
                .bound_field = Some("different".into());
            assert!(review.check(&changed).is_err());
            changed = stages.clone();
            changed[4].stage.canonical_arguments = None;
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

#[tokio::test]
async fn hidden_replies_are_independent_of_values_and_predicate_matches() -> Result<()> {
    async fn run(secret: &str, expression: &str) -> Result<(String, String)> {
        let dir = tempfile::tempdir()?;
        let rules = AgentApprovalStore::new(dir.path().into());
        let store = rules.chats();
        let id = store
            .create("local".parse()?, "Chat".into(), String::new(), User)?
            .chat_id;
        let call = propose_commands(&store, id, &[expression])?[0];
        let results = store.session(id)?;
        results.variables.lock().await.set(
            "hidden",
            cloud_terrastodon_app::CliOutput::facet(vec![secret.to_string()])
                .with_disclosure(cloud_terrastodon_execution::DisclosurePolicy::Hidden),
        )?;
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                );
                // Stop at the next inference boundary. No model or network is needed.
                for _ in 0..24 {
                    match store.snapshot(id)?.status.state {
                        ChatState::AwaitingInference { .. } => break,
                        ChatState::AwaitingApproval { revision, .. } => {
                            approve_pending_once(
                                &store,
                                &rules,
                                id,
                                call,
                                revision,
                                vec![],
                                crate::AgentApprovalRule::Allow,
                            )?;
                        }
                        ChatState::AwaitingDisclosure { .. } => {
                            panic!("Hidden results must stay out of disclosure review");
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

                assert!(
                    matches!(snapshot.status.state, ChatState::AwaitingInference { .. }),
                    "Did not finish the hidden call: {:?}",
                    snapshot.status.state
                );
                let reply = record.model_reply.as_ref().unwrap().message.content.clone();
                assert!(reply.contains("[[tool-result:#0]]"), "{record:?}");
                assert!(results.preview(call, 0).is_some());
                assert!(
                    crate::ShellToolResults::default()
                        .preview(call, 0)
                        .is_none()
                );
                assert!(results.preview(call, 1).is_none());
                let transcript = facet_json::to_string(
                    &snapshot
                        .clone()
                        .visible_to(Agent)
                        .messages
                        .iter()
                        .map(|m| &m.message.content)
                        .collect::<Vec<_>>(),
                )?;
                let log = std::fs::read_to_string(rules.decision_log_path())?;
                for payload in ["secret-alpha", "secret-beta"] {
                    assert!(!log.contains(payload));
                    assert!(!transcript.contains(payload));
                }
                Ok((reply, transcript))
            })
            .await
    }
    for expression in ["$hidden", r#"$hidden | where { $_ < "secret-ax" } | count"#] {
        assert_eq!(
            run("secret-alpha", expression).await?,
            run("secret-beta", expression).await?
        );
    }
    Ok(())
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
                    ChatState::AwaitingApproval { revision, .. } => {
                        approve_pending_once(
                            &store,
                            &rules,
                            id,
                            call,
                            revision,
                            vec![],
                            crate::AgentApprovalRule::Allow,
                        )?;
                    }
                    ChatState::AwaitingDisclosure { revision, .. } => {
                        store.submit_review(id, call, revision, ChatReviewChoice::Share, || {
                            Ok(())
                        })?;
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
                denied.model_text(&results, 0, 0, false, None)?,
                ("Output withheld by policy".to_owned(), false)
            );
            let (expired, withheld_expired) =
                record.model_text(&crate::ShellToolResults::default(), 0, 4096, true, None)?;
            assert!(withheld_expired);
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
            let (notice, withheld_long) = long_text.model_text(&live, 0, 100_000, true, None)?;
            assert!(withheld_long);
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
            ..Default::default()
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
            choice: run.clone(),
            reviewer: None,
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
async fn parse_rejection_without_a_command_needs_disclosure_review() -> Result<()> {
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
            {
                let id = store
                    .create("local".parse()?, "Parse error".into(), String::new(), User)?
                    .chat_id;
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
                assert!(matches!(
                    snapshot.status.state,
                    ChatState::AwaitingDisclosure { .. }
                ));
            }
            Ok(())
        })
        .await
}

#[tokio::test]
async fn chat_parity_default_approval_reviews_the_tool_command_and_result_separately() -> Result<()>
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
            profile: crate::CommandProfileId::default(),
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
            approve_pending_once(
                &store,
                &rules,
                id,
                call,
                revision,
                vec![0],
                crate::AgentApprovalRule::Allow,
            )?;
            // A notebook driving this chat already has a policy against the same log.
            let log = cloud_terrastodon_execution::OperationAuthorizationDecisionLog::open_shared(
                rules.decision_log_path(),
            )?;
            let executor =
                executor.with_authorization_policy(Arc::new(crate::CommandProfilePolicy::new(
                    crate::CommandProfile::default(),
                    rules.load()?.shell_rules().to_vec(),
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
            let history = crate::SafetyHistoryArgs::default().list(&rules)?;
            let checks = history.iter().filter(|entry| entry.chat == Some(id) && entry.call == Some(call))
                .collect::<Vec<_>>();
            assert!(checks.iter().any(|row| row.phase == crate::RulePhase::Admission && row.decision == crate::RuleVerdict::Ask));
            assert_eq!(checks.iter().filter(|row| row.phase == crate::RulePhase::Disclosure && row.decision == crate::RuleVerdict::Ask).count(), 1);
            let metadata = std::fs::read_to_string(dir.path().join("rule-history.ndjson"))?;
            assert!(!metadata.contains("private") && !metadata.contains("local only"));
            let chat = store.snapshot(id)?;
            let c = chat.call(call)?;
            assert!(
                c.local_text().unwrap().contains("private"),
                "{:?}",
                c.outcome
            );
            assert_eq!(
                c.model_reply.as_ref().unwrap().message.content,
"Output withheld by policy"
);
assert!(matches!(&c.review,Some(ChatReviewChoice::Deny{reason:Some(reason),..}) if reason=="local only"));
for event in store.history(id)?{
assert!(!facet_json::to_string(&event.visible_to(Agent))?.contains("local only"));
}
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
