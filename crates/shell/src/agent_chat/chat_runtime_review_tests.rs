//! Durable-driver ports of the deleted `agent_chat_tool_handler_tests.rs`.
//!
//! Each scenario drives a real `ChatStore` journal with synthetic proposals and
//! an offline executor. No model or service request is made.

use super::*;
use crate::AgentApprovalRule;
use crate::AgentApprovalStore;
use crate::AgentChatThreadId;
use crate::AgentShellCommand;
use crate::CloudTerrastodonShellExpression;
use crate::ShellRuleExpression;
use cloud_terrastodon_azure::ArbitraryJson;
use cloud_terrastodon_cache::WorkCache;
use cloud_terrastodon_execution::AnonymousAuthenticationProvider;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionOrigin::Agent;
use cloud_terrastodon_execution::ExecutionOrigin::User;
use cloud_terrastodon_execution::OperationAuthorizationArgumentMatch;
use cloud_terrastodon_execution::OperationAuthorizationDecisionLog;
use cloud_terrastodon_execution::OperationAuthorizationDecisionResponse;
use cloud_terrastodon_execution::OperationAuthorizationPermitDetails;
use cloud_terrastodon_execution::OperationAuthorizationScope;
use cloud_terrastodon_ollama_types::*;
use eyre::Result;
use eyre::WrapErr;
use std::sync::Arc;
use teamy_cancellation::CancellationToken;

fn enable_disclosure(rules: &AgentApprovalStore, action: AgentApprovalRule) -> Result<()> {
    let source = match action {
        AgentApprovalRule::Deny => {
            "if { $request | is ResultDisclosure } { deny --reason withheld }"
        }
        AgentApprovalRule::Allow => "if { $request | is ResultDisclosure } { permit }",
        AgentApprovalRule::Ask => "if { $request | is ResultDisclosure } { require-review }",
    };
    let record = rules.propose_rule(&Default::default(), None, source.parse()?, None)?;
    rules.review_rule(&record.id, record.current.revision, true)?;
    Ok(())
}

fn create_chat(store: &ChatStore, title: &str) -> Result<AgentChatThreadId> {
    Ok(store
        .create("local".parse()?, title.into(), String::new(), User)?
        .chat_id)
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

/// Advance one durable transition at a time until the chat blocks for a review
/// or reaches a terminal state.
async fn drive_to_boundary(
    store: &ChatStore,
    id: AgentChatThreadId,
    rules: &AgentApprovalStore,
    executor: &CloudTerrastodonExecutor,
    results: &crate::ShellToolResults,
) -> Result<ChatSnapshot> {
    for _ in 0..40 {
        let snapshot = store.snapshot(id)?;
        if snapshot.status.state.blocked()
            || snapshot.status.state.terminal()
            || matches!(snapshot.status.state, ChatState::AwaitingInference { .. })
        {
            return Ok(snapshot);
        }
        store
            .drive(id, rules, executor, results, ChatDriveMode::Step)
            .await?;
    }
    Err(eyre::eyre!("chat did not reach a review or terminal state"))
}

fn approve_pending_once(
    store: &ChatStore,
    rules: &AgentApprovalStore,
    id: AgentChatThreadId,
    call: ChatCallId,
    revision: u64,
    deferred: Vec<usize>,
    sharing: AgentApprovalRule,
) -> Result<()> {
    use cloud_terrastodon_execution::CallerPrincipal;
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
        use cloud_terrastodon_execution::OutputDisclosureChoice;
        let mut draft = ReviewResponseDraft::allow_once(&req)?;
        if let ReviewResponseDraft::Permit(permit) = &mut draft {
            permit.output_disclosure = match sharing {
                AgentApprovalRule::Allow => OutputDisclosureChoice::ShareAutomatically,
                AgentApprovalRule::Ask => OutputDisclosureChoice::ReviewOutputFirst,
                AgentApprovalRule::Deny => OutputDisclosureChoice::KeepHiddenFromModel,
            };
        }
        submission.answer(index, &req, draft, vec![], None)?;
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
async fn unprovisioned_identity_asks_before_provider_preparation_in_both_hosts() -> Result<()> {
    use crate::CommandProfileId;
    use crate::CommandProfilePolicy;
    use crate::SafetyRuleTemplate;
    use crate::SafetyRuleTemplateArgs;
    use crate::ShellVariables;
    use cloud_terrastodon_auth_types::CloudTerrastodonAccountCredential;
    use cloud_terrastodon_auth_types::CloudTerrastodonAccountProfile;
    use cloud_terrastodon_auth_types::CloudTerrastodonAccountScope;
    use cloud_terrastodon_execution::ExpressionSurface;
    use cloud_terrastodon_execution::OperationAuthorizationScopeContext;
    use cloud_terrastodon_registry::InvocationDenied;

    let dir = tempfile::tempdir()?;
    let rules = AgentApprovalStore::new(dir.path().into());
    let store = rules.chats();
    let id = create_chat(&store, "Offline identity")?;
    let tenant = "11111111-1111-4111-8111-111111111111";
    let account = CloudTerrastodonAccountProfile::new(
        "33333333-3333-4333-8333-333333333333".parse()?,
        "sample".parse()?,
        CloudTerrastodonAccountCredential::AzureCli {
            tenant_id: tenant.parse()?,
        },
    );
    let command = format!("az rg list --tenant {tenant} --account sample");
    let call = propose_commands(&store, id, &[&command])?[0];

    // Let the human enter run-as. The inner command still needs its own answer.
    let human = SafetyRuleTemplateArgs {
        template: SafetyRuleTemplate::HumanReads,
        account: None,
        tenant: None,
    };
    let grant = rules.propose_rule(&CommandProfileId::base(), None, human.expression()?, None)?;
    let policy = rules.review_rule(&grant.id, 1, true)?;
    CancellationToken::new().with_async_scope(async |scope| {
        // The isolated demo scope suppresses fallback to the machine's tenant catalogue.
        let executor = CloudTerrastodonExecutor::new(
            WorkCache::temporary()?, Arc::new(AnonymousAuthenticationProvider), scope,
        ).with_account_scope(CloudTerrastodonAccountScope::from(&account));

        let notebook = executor.with_scope_context(
            OperationAuthorizationScopeContext::default()
                .with_notebook_id("book").with_cell_id("cell")
                .with_surface(ExpressionSurface::NotebookCell)
        ).with_authorization_policy(Arc::new(CommandProfilePolicy::for_agent(
            &CommandProfileId::base(), &policy, OperationAuthorizationDecisionLog::in_memory(),
        )?));
        let error = format!("run-as agent {{ {command} }}").parse::<CloudTerrastodonShellExpression>()?
            .prepare_notebook_with_variables_in(&notebook, Some(&ShellVariables::default()), false, &rules)
            .await.err().expect("the agent must wait for approval");
        assert!(error.downcast_ref::<InvocationDenied>().is_some_and(InvocationDenied::is_approval_required), "{error:#}");
        assert!(format!("{error:#}").contains("resource-group list"), "{error:#}");

        let results = store.session(id)?;
        let pending = drive_to_boundary(&store, id, &rules, &executor, &results).await?;
        assert!(matches!(pending.status.state, ChatState::AwaitingApproval { call: waiting, .. } if waiting == call), "{:?}", pending.status.state);
        let stage = &pending.call(call)?.stages[0];
        assert!(stage.review.stage.invocation.contains("sample"));
        assert_eq!(stage.review.evaluation.effective_rule, AgentApprovalRule::Ask);
        assert!(results.for_call(call)?.is_none());
        eyre::Ok(())
    }).await
}

#[tokio::test]
async fn chat_profile_tests_compare_another_profile_without_borrowing_its_permissions() -> Result<()>
{
    use crate::CommandProfileId;
    use crate::RuleTestResult;
    use crate::RuleVerdict;

    let dir = tempfile::tempdir()?;
    let rules = AgentApprovalStore::new(dir.path().into());
    let store = rules.chats();
    let local = CommandProfileId::new("local")?;
    let other = CommandProfileId::new("other")?;
    rules.create_profile(local.clone(), None)?;
    rules.create_profile(other.clone(), None)?;
    for (profile, name, action, scope_prefix) in [
        (&local, "safety test", AgentApprovalRule::Allow, None),
        (&local, "echo", AgentApprovalRule::Deny, Some("Execution")),
        (
            &other,
            "echo",
            AgentApprovalRule::Allow,
            Some("ResultDisclosure"),
        ),
    ] {
        let op = AgentShellCommand::resolve(name)?.canonical_operation_name();
        let op_arg = crate::shell_token_stream::ShellTokenStream::quote_argument(
            &facet_json::to_string(&op)?,
        );
        let body = match action {
            AgentApprovalRule::Allow => "permit --any-args",
            AgentApprovalRule::Deny => "deny --reason blocked",
            AgentApprovalRule::Ask => "require-review",
        };
        let expression: ShellRuleExpression = match scope_prefix {
            Some(variant) => format!(
                "if {{ $request | is {variant} }} {{ if {{ $request.operation | is {op_arg} }} {{ {body} }} }}"
            )
            .parse()?,
            None => format!("if {{ $request.operation | is {op_arg} }} {{ {body} }}").parse()?,
        };
        let record = rules.propose_rule(profile, None, expression, None)?;
        rules.review_profile_rule(profile, &record.id, record.current.revision, true)?;
    }
    let id = create_chat(&store, "Compare policies")?;
    store.append(
        id,
        None,
        User,
        ChatChange::Permissions {
            profile: local.clone(),
        },
    )?;
    let calls = propose_commands(
        &store,
        id,
        &[
            "echo secret | safety test",
            "echo secret | safety test --profile other",
            "echo secret",
        ],
    )?;
    CancellationToken::new().with_async_scope(async |scope| {
        let executor = CloudTerrastodonExecutor::new(
            WorkCache::temporary()?, Arc::new(AnonymousAuthenticationProvider), scope,
        );
        let results = store.session(id)?;
        let chat = drive_to_boundary(&store, id, &rules, &executor, &results).await?;
        assert!(matches!(chat.status.state, ChatState::AwaitingDisclosure { call, .. } if call == calls[2]), "{:?}", chat.status.state);
        for (call, profile, execute, disclose) in [
            (calls[0], &local, RuleVerdict::Deny, RuleVerdict::Abstain),
            (calls[1], &other, RuleVerdict::Abstain, RuleVerdict::Permit),
        ] {
            let (_, value) = results.for_call(call)?.unwrap();
            let rows = value.peek_facet().unwrap().get::<Vec<RuleTestResult>>()?;
            assert_eq!(rows.len(), 1);
            let row = &rows[0];
            assert_eq!(row.origin, Agent);
            assert_eq!(&row.profile, profile);
            assert_eq!((row.execute, row.disclose), (execute, disclose));
            assert!(chat.call(call)?.model_reply.is_some());
        }
        assert!(matches!(chat.call(calls[2])?.outcome, ChatOutcome::Rejected(_)));
        assert!(results.for_call(calls[2])?.is_none());
        assert_eq!(chat.status.profile, local);
        eyre::Ok(())
    }).await
}

#[tokio::test]
async fn changing_profiles_during_a_chat_rechecks_execution_and_withdraws_automatic_sharing()
-> Result<()> {
    let dir = tempfile::tempdir()?;
    let rules = AgentApprovalStore::new(dir.path().into());
    let store = rules.chats();
    let id = create_chat(&store, "Change profiles")?;
    let call = propose_commands(&store, id, &["echo private"])?[0];
    let permissive = crate::CommandProfileId::new("local")?;
    rules.create_profile(permissive.clone(), None)?;
    let rule = rules.propose_rule(&permissive, None, "permit".parse()?, None)?;
    rules.review_profile_rule(&permissive, &rule.id, 1, true)?;
    let switch = |profile| store.append(id, None, User, ChatChange::Permissions { profile });
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            );
            let results = store.session(id)?;
            let pending = drive_to_boundary(&store, id, &rules, &executor, &results).await?;
            let ChatState::AwaitingApproval { revision, .. } = pending.status.state else {
                panic!("expected new chat to ask")
            };
            switch(permissive.clone())?;
            assert!(
                store
                    .submit_review(id, call, revision, ChatReviewChoice::Retry, || Ok(()))
                    .is_err()
            );
            for _ in 0..8 {
                if matches!(store.snapshot(id)?.status.state, ChatState::Replying(_)) {
                    break;
                }
                store
                    .drive(id, &rules, &executor, &results, ChatDriveMode::Step)
                    .await?;
            }
            let ready = store.snapshot(id)?;
            assert!(
                matches!(ready.status.state, ChatState::Replying(_)),
                "{:?}",
                ready.status.state
            );
            assert!(matches!(
                ready.call(call)?.outcome,
                ChatOutcome::Succeeded(_)
            ));
            switch(crate::CommandProfileId::base())?;
            let held = drive_to_boundary(&store, id, &rules, &executor, &results).await?;
            assert!(matches!(
                held.status.state,
                ChatState::AwaitingDisclosure { .. }
            ));
            assert!(held.call(call)?.model_reply.is_none());
            switch(permissive.clone())?;
            let resumed = drive_to_boundary(&store, id, &rules, &executor, &results).await?;
            assert!(
                resumed
                    .call(call)?
                    .model_reply
                    .as_ref()
                    .unwrap()
                    .message
                    .content
                    .contains("private")
            );
            assert_eq!(resumed.status.profile, permissive);
            assert_eq!(
                rules.load()?.active_profile_id(),
                &crate::CommandProfileId::base()
            );
            eyre::Ok(())
        })
        .await
}

#[tokio::test]
async fn dispatch_rechecks_automatic_stages_without_fabricating_answers() -> Result<()> {
    use super::chat_review::ChatReview;
    use cloud_terrastodon_execution::CallerPrincipal;
    use cloud_terrastodon_execution::ReviewResponseDraft;
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            );
            for revoke in [false, true] {
                let dir = tempfile::tempdir()?;
                let rules = AgentApprovalStore::new(dir.path().into());
                let store = rules.chats();
                let id = create_chat(&store, "Dispatch")?;
                let source = if revoke {
                    "echo first; echo second"
                } else {
                    "echo second"
                };
                let cid = propose_commands(&store, id, &[source])?[0];
                let chat = store.snapshot(id)?;
                let mut call = chat.call(cid)?.clone();
                let results = store.session(id)?;
                let log =
                    OperationAuthorizationDecisionLog::open_shared(rules.decision_log_path())?;
                if !revoke {
                    rules.enable_test_reads()?;
                }
                let review = ChatReview::new(&executor, &rules, &chat, &call, &results)?;
                let (_, planned) = review.prepare().await?;
                let last = planned
                    .last()
                    .unwrap()
                    .stage
                    .decision_for_executor(&review.executor);
                let mut standing = None;
                if revoke {
                    assert_eq!(planned.len(), 2);
                    let ReviewResponseDraft::Permit(mut draft) =
                        ReviewResponseDraft::allow_once(&last)?
                    else {
                        panic!()
                    };
                    draft.scope = OperationAuthorizationScope::Thread(id.to_string());
                    let permit = draft.into_permit_details(&last, jiff::Timestamp::now())?;
                    standing = Some(permit.permit_id);
                    log.record_decision(OperationAuthorizationDecisionResponse::permit(permit))?;
                    let first = planned[0].stage.decision_for_executor(&review.executor);
                    let mut answer =
                        crate::ReviewSubmission::chat(id, cid, 1, CallerPrincipal::Human);
                    answer.answer(
                        0,
                        &first,
                        ReviewResponseDraft::allow_once(&first)?,
                        vec![],
                        None,
                    )?;
                    call.review = Some(answer.choice(AgentApprovalRule::Allow)?);
                    answer.submit(&log, None)?;
                    call.execution = ChatGate::Approved;
                }
                call.stages = planned.into_iter().map(Into::into).collect();
                let review = ChatReview::new(&executor, &rules, &chat, &call, &results)?;
                let (prepared, stages) = review.prepare().await?;
                assert_eq!(
                    stages.last().unwrap().evaluation.effective_rule,
                    AgentApprovalRule::Allow
                );
                if let Some(id) = standing {
                    log.revoke_permit(id, jiff::Timestamp::now(), None)?;
                } else {
                    rules.enable_shell_rules(vec!["require-review".parse()?])?;
                }
                let before = log.history_for_operation(&last.operation)?;
                assert!(review.execute(prepared, &stages, None).await.is_err());
                assert_eq!(log.history_for_operation(&last.operation)?, before);
            }
            eyre::Ok(())
        })
        .await
}

#[tokio::test]
async fn an_invalid_projection_returns_field_names_before_pipeline_approval() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let rules = AgentApprovalStore::new(dir.path().into());
    let store = rules.chats();
    let id = create_chat(&store, "Projection")?;
    let call = propose_commands(
        &store,
        id,
        &["az resource-group list | select subscription_id"],
    )?[0];
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            );
            let results = store.session(id)?;
            let snapshot = drive_to_boundary(&store, id, &rules, &executor, &results).await?;
            assert!(
                !matches!(snapshot.status.state, ChatState::AwaitingApproval { .. }),
                "an invalid projection must not request pipeline approval: {:?}",
                snapshot.status.state
            );
            let reason = snapshot.call(call)?.local_text().unwrap_or_default();
            assert!(
                reason.contains("select cannot find \"subscription_id\""),
                "{reason}"
            );
            assert!(reason.contains("\"subscription_name\""), "{reason}");
            Ok(())
        })
        .await
}

#[tokio::test]
async fn multiline_command_rejection_requires_disclosure_before_the_model_sees_it() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let rules = AgentApprovalStore::new(dir.path().into());
    let store = rules.chats();
    let id = create_chat(&store, "Rejection")?;
    let call = propose_commands(&store, id, &["not-exist"])?[0];
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            );
            let results = store.session(id)?;
            let snapshot = drive_to_boundary(&store, id, &rules, &executor, &results).await?;
            assert!(
                !matches!(snapshot.status.state, ChatState::AwaitingApproval { .. }),
                "a parse rejection must not request pipeline approval"
            );
            let record = snapshot.call(call)?;
            let reason = record.local_text().unwrap_or_default();
            assert!(
                reason.contains("could not parse command-line arguments"),
                "{reason}"
            );
            assert!(
                reason.contains("unexpected argument: not-exist"),
                "{reason}"
            );
            assert!(record.model_reply.is_none());
            let ChatState::AwaitingDisclosure { revision, .. } = snapshot.status.state else {
                panic!("a parse failure still needs disclosure review")
            };
            store.submit_review(id, call, revision, ChatReviewChoice::Share, || Ok(()))?;
            let shared = drive_to_boundary(&store, id, &rules, &executor, &results).await?;
            let model_text = shared
                .call(call)?
                .model_reply
                .as_ref()
                .map(|reply| reply.message.content.as_str())
                .unwrap_or_default();
            assert!(!model_text.contains('\x1b'), "{model_text:?}");
            assert_eq!(model_text, strip_ansi_escapes::strip_str(reason));
            Ok(())
        })
        .await
}

#[tokio::test]
async fn as_text_sends_plain_text_instead_of_json() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let rules = AgentApprovalStore::new(dir.path().into());
    let store = rules.chats();
    rules.enable_test_reads()?;
    enable_disclosure(&rules, AgentApprovalRule::Allow)?;
    let id = create_chat(&store, "Text")?;
    store.append(
        id,
        None,
        User,
        ChatChange::Limits(ChatLimits {
            context_tokens: Some(100_000),
            share_tokens: Some(20_000),
            ..Default::default()
        }),
    )?;
    let call = propose_commands(&store, id, &["help --text | as text"])?[0];
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            );
            let results = store.session(id)?;
            let snapshot = drive_to_boundary(&store, id, &rules, &executor, &results).await?;
            let record = snapshot.call(call)?;
            assert!(record.local_text().is_some(), "{:?}", record.outcome);
            let reply = record
                .model_reply
                .as_ref()
                .map(|reply| reply.message.content.clone())
                .unwrap_or_default();
            let trimmed = reply.trim_start();
            assert!(!trimmed.starts_with('{'));
            assert!(!trimmed.starts_with('"'));
            assert!(!trimmed.starts_with('['));
            assert!(
                reply.contains('\n'),
                "expected plain multi-line help text: {reply:?}"
            );
            Ok(())
        })
        .await
}

#[tokio::test]
async fn restricted_thread_denies_prompt_changes_despite_default_profile_permit() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let rules = AgentApprovalStore::new(dir.path().into());
    let store = rules.chats();
    let id = create_chat(&store, "Read only")?;
    let prompt_store = rules.prompt_store();
    let original = prompt_store.load()?;
    rules.enable_shell_rules(vec!["permit".parse()?])?;
    let restricted = crate::CommandProfileId::new("restricted")?;
    rules.create_profile(restricted.clone(), Some(&crate::CommandProfileId::base()))?;
    let deny = rules.propose_rule(
        &restricted,
        None,
        "if { $request | is Execution } { deny --reason restricted }".parse()?,
        None,
    )?;
    rules.review_profile_rule(&restricted, &deny.id, 1, true)?;
    store.append(
        id,
        None,
        User,
        ChatChange::Permissions {
            profile: restricted,
        },
    )?;
    let call = propose_commands(&store, id, &["agent prompt set 'Changed prompt'"])?[0];
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            );
            let results = store.session(id)?;
            let snapshot = drive_to_boundary(&store, id, &rules, &executor, &results).await?;
            let reason = snapshot.call(call)?.local_text().unwrap_or_default();
            assert!(reason.contains("restricted"), "{reason}");
            assert_eq!(prompt_store.load()?, original);
            Ok(())
        })
        .await
}

#[tokio::test]
async fn retry_reevaluates_a_waiting_pipeline_with_saved_rules() -> Result<()> {
    let echo_operation = AgentShellCommand::resolve("echo")?.canonical_operation_name();
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            );
            for action in [AgentApprovalRule::Allow, AgentApprovalRule::Deny] {
                let dir = tempfile::tempdir()?;
                let rules = AgentApprovalStore::new(dir.path().into());
                let store = rules.chats();
                let id = create_chat(&store, action.label())?;

                let call = propose_commands(&store, id, &["echo hello"])?[0];
                let results = store.session(id)?;
                let waiting = drive_to_boundary(&store, id, &rules, &executor, &results).await?;
                let ChatState::AwaitingApproval { revision, .. } = waiting.status.state else {
                    panic!(
                        "expected a waiting pipeline review, got {:?}: {:?}",
                        waiting.status.state,
                        waiting.calls[0]
                            .stages
                            .iter()
                            .map(|s| &s.review.evaluation)
                            .collect::<Vec<_>>()
                    )
                };
                let rule =
                    ShellRuleExpression::for_operation_decision(&echo_operation, None, action)?;
                rules.enable_shell_rules(vec![rule])?;
                store.submit_review(id, call, revision, ChatReviewChoice::Retry, || Ok(()))?;
                let snapshot = drive_to_boundary(&store, id, &rules, &executor, &results).await?;
                let record = snapshot.call(call)?;
                if action == AgentApprovalRule::Allow {
                    assert!(
                        matches!(&record.outcome, ChatOutcome::Succeeded(text) if text.contains("hello")),
                        "{:?}",
                        record.outcome
                    );
                } else {
                    let reason = record.local_text().unwrap_or_default();
                    assert!(reason.contains("Denied"), "{reason}");
                    assert!(reason.contains("EchoCommand"), "{reason}");
                }
            }
            Ok(())
        })
        .await
}

#[tokio::test]
async fn a_permit_saved_in_chat_applies_to_the_next_tool_call() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let rules = AgentApprovalStore::new(dir.path().into());
    let store = rules.chats();
    let id = create_chat(&store, "Permit")?;
    let calls = propose_commands(&store, id, &["echo hello", "echo hello"])?;
    let call = calls[0];
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            );
            let results = store.session(id)?;
            let waiting = drive_to_boundary(&store, id, &rules, &executor, &results).await?;
            let ChatState::AwaitingApproval { revision, .. } = waiting.status.state else {
                panic!("expected an approval review, got {:?}", waiting.status.state)
            };
            let stage = waiting.call(call)?.stages[0].restored();
            let permit = OperationAuthorizationPermitDetails {
                pipeline_match: None,
                resource_grants: Vec::new(),
                granted_by: None,
                review_tx_id: None,
                delegatable: false,
                permit_id: OperationAuthorizationPermitDetails::new_permit_id(),
                operation: stage.stage.operation_name.clone(),
                granted_at: jiff::Timestamp::now(),
                grant_timespan: None,
                execution_timeout: None,
                max_uses: None,
                scope: OperationAuthorizationScope::GlobalForOrigin(Agent),
                argument_match: OperationAuthorizationArgumentMatch::AnyArguments,
                approved_subspace_snapshot: stage.stage.subspace_snapshot(),
                rule_id: None,
                note: Some("Permit saved from the chat review".to_owned()),
            };
            store.submit_review(id, call, revision, ChatReviewChoice::Run {
                granted: vec![0],
                sharing: AgentApprovalRule::Allow,
                deferred: vec![],
            }, || {
                OperationAuthorizationDecisionLog::open_shared(rules.decision_log_path())?
                    .record_decision(OperationAuthorizationDecisionResponse::permit(permit))?;
                Ok(())
            })?;
            let snapshot = drive_to_boundary(&store, id, &rules, &executor, &results).await?;
            for call in calls {
                assert!(
                    matches!(&snapshot.call(call)?.outcome, ChatOutcome::Succeeded(text) if text.contains("hello")),
                    "the saved permit should cover the next call: {:?}",
                    snapshot.call(call)?.outcome
                );
            }
            Ok(())
        })
        .await
}

#[tokio::test]
async fn thread_scoped_permit_applies_within_budget_and_stops_after_revocation() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let rules = AgentApprovalStore::new(dir.path().into());
    let store = rules.chats();
    enable_disclosure(&rules, AgentApprovalRule::Allow)?;
    let id = create_chat(&store, "Thread permit")?;
    let calls = propose_commands(&store, id, &["echo hello", "echo hello", "echo hello"])?;
    let call = calls[0];
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            );
            let results = store.session(id)?;
            let waiting = drive_to_boundary(&store, id, &rules, &executor, &results).await?;
            let stage = waiting.call(call)?.stages[0].restored();
            let log = OperationAuthorizationDecisionLog::open_shared(rules.decision_log_path())?;
            let permit = OperationAuthorizationPermitDetails {
                pipeline_match: None,
                resource_grants: Vec::new(),
                granted_by: None,
                review_tx_id: None,
                delegatable: false,
                permit_id: OperationAuthorizationPermitDetails::new_permit_id(),
                operation: stage.stage.operation_name.clone(),
                granted_at: jiff::Timestamp::now(),
                grant_timespan: None,
                execution_timeout: None,
                max_uses: Some(2),
                scope: OperationAuthorizationScope::Thread(id.to_string()),
                argument_match: OperationAuthorizationArgumentMatch::AnyArguments,
                approved_subspace_snapshot: stage.stage.subspace_snapshot(),
                rule_id: None,
                note: Some("Allow twice in this thread".to_owned()),
            };
            let permit_id = permit.permit_id;
            log.record_decision(OperationAuthorizationDecisionResponse::permit(permit))?;

            // The waiting call is covered by the newly recorded thread permit.
            store.submit_review(
                id,
                call,
                match waiting.status.state {
                    ChatState::AwaitingApproval { revision, .. } => revision,
                    _ => unreachable!(),
                },
                ChatReviewChoice::Retry,
                || Ok(()),
            )?;
            let snapshot = drive_to_boundary(&store, id, &rules, &executor, &results).await?;
            assert!(matches!(
                &snapshot.call(calls[0])?.outcome,
                ChatOutcome::Succeeded(_)
            ));
            assert!(matches!(
                &snapshot.call(calls[1])?.outcome,
                ChatOutcome::Succeeded(_)
            ));
            assert!(
                matches!(snapshot.status.state, ChatState::AwaitingApproval { .. }),
                "an exhausted permit must ask again: {:?}",
                snapshot.status.state
            );
            assert!(!matches!(
                &snapshot.call(calls[2])?.outcome,
                ChatOutcome::Succeeded(_)
            ));
            assert_eq!(log.usage_count(permit_id)?, 2);
            Ok(())
        })
        .await
}

#[tokio::test]
async fn a_revoked_thread_permit_stops_covering_the_next_call() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let rules = AgentApprovalStore::new(dir.path().into());
    let store = rules.chats();
    enable_disclosure(&rules, AgentApprovalRule::Allow)?;
    let id = create_chat(&store, "Revoked permit")?;
    let stage = "echo hello"
        .parse::<CloudTerrastodonShellExpression>()?
        .review_read_only()?
        .remove(0);
    let log = OperationAuthorizationDecisionLog::open_shared(rules.decision_log_path())?;
    let permit = OperationAuthorizationPermitDetails {
        pipeline_match: None,
        resource_grants: Vec::new(),
        granted_by: None,
        review_tx_id: None,
        delegatable: false,
        permit_id: OperationAuthorizationPermitDetails::new_permit_id(),
        operation: stage.operation_name.clone(),
        granted_at: jiff::Timestamp::now(),
        grant_timespan: None,
        execution_timeout: None,
        max_uses: None,
        scope: OperationAuthorizationScope::Thread(id.to_string()),
        argument_match: OperationAuthorizationArgumentMatch::AnyArguments,
        approved_subspace_snapshot: stage.subspace_snapshot(),
        rule_id: None,
        note: Some("Thread permit to revoke".to_owned()),
    };
    let permit_id = permit.permit_id;
    log.record_decision(OperationAuthorizationDecisionResponse::permit(permit))?;
    let calls = propose_commands(&store, id, &["echo hello", "echo hello"])?;
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            );
            let results = store.session(id)?;
            for _ in 0..20 {
                if matches!(
                    store.snapshot(id)?.call(calls[0])?.outcome,
                    ChatOutcome::Succeeded(_)
                ) {
                    break;
                }
                store
                    .drive(id, &rules, &executor, &results, ChatDriveMode::Step)
                    .await?;
            }
            assert!(matches!(
                store.snapshot(id)?.call(calls[0])?.outcome,
                ChatOutcome::Succeeded(_)
            ));
            log.revoke_permit(permit_id, jiff::Timestamp::now(), None)?;
            let snapshot = drive_to_boundary(&store, id, &rules, &executor, &results).await?;
            assert!(
                matches!(snapshot.status.state, ChatState::AwaitingApproval { .. }),
                "a revoked permit must ask again: {:?}",
                snapshot.status.state
            );
            assert!(!matches!(
                &snapshot.call(calls[1])?.outcome,
                ChatOutcome::Succeeded(_)
            ));
            Ok(())
        })
        .await
}

#[tokio::test]
async fn deferred_permit_decision_pauses_after_results_and_covers_subsequent_calls() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let rules = AgentApprovalStore::new(dir.path().into());
    let store = rules.chats();
    let id = create_chat(&store, "Deferred permit")?;
    enable_disclosure(&rules, AgentApprovalRule::Allow)?;
    let calls = propose_commands(&store, id, &["echo hello", "echo hello"])?;
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            );
            let results = store.session(id)?;
            let snapshot = drive_to_boundary(&store, id, &rules, &executor, &results).await?;
            let ChatState::AwaitingApproval { revision, .. } = snapshot.status.state else {
                panic!("expected the command review, got {:?}", snapshot.status.state)
            };
            approve_pending_once(
                &store,
                &rules,
                id,
                calls[0],
                revision,
                vec![0],
                AgentApprovalRule::Allow,
            )?;
            let snapshot = drive_to_boundary(&store, id, &rules, &executor, &results).await?;
            let ChatState::AwaitingDisclosure { revision, .. } = snapshot.status.state else {
                panic!(
                    "a deferred stage must pause for a post-run review even when sharing is allowed: {:?}",
                    snapshot.status.state
                )
            };
            assert!(matches!(
                &snapshot.call(calls[0])?.review,
                Some(ChatReviewChoice::Run { deferred, .. }) if deferred == &vec![0]
            ));
            let stage = snapshot.call(calls[0])?.stages[0].restored();
            let permit = OperationAuthorizationPermitDetails {
                pipeline_match: None,
                resource_grants: Vec::new(),
                granted_by: None,
                review_tx_id: None,
                delegatable: false,
                permit_id: OperationAuthorizationPermitDetails::new_permit_id(),
                operation: stage.stage.operation_name.clone(),
                granted_at: jiff::Timestamp::now(),
                grant_timespan: None,
                execution_timeout: None,
                max_uses: None,
                scope: OperationAuthorizationScope::GlobalForOrigin(Agent),
                argument_match: OperationAuthorizationArgumentMatch::AnyArguments,
                approved_subspace_snapshot: stage.stage.subspace_snapshot(),
                rule_id: None,
                note: Some("Promoted after seeing results".to_owned()),
            };
            store.submit_review(id, calls[0], revision, ChatReviewChoice::Share, || {
                OperationAuthorizationDecisionLog::open_shared(rules.decision_log_path())?
                    .record_decision(OperationAuthorizationDecisionResponse::permit(permit))?;
                Ok(())
            })?;
            let snapshot = drive_to_boundary(&store, id, &rules, &executor, &results).await?;
            assert!(matches!(&snapshot.call(calls[0])?.outcome, ChatOutcome::Succeeded(_)));
            assert!(
                matches!(&snapshot.call(calls[1])?.outcome, ChatOutcome::Succeeded(_)),
                "the promoted permit should cover the next call: {:?}",
                snapshot.call(calls[1])?.outcome
            );
            Ok(())
        })
        .await
}

#[tokio::test]
async fn optional_deny_reasons_reach_model_and_stopped_notice() -> Result<()> {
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

            // 1. Deny the tool call and continue with a reason.
            let id = create_chat(&store, "Deny tool")?;
            let call = propose_commands(&store, id, &["echo hello"])?[0];
            let results = store.session(id)?;
            let waiting = drive_to_boundary(&store, id, &rules, &executor, &results).await?;
            let ChatState::AwaitingApproval { revision, .. } = waiting.status.state else {
                panic!("expected tool review")
            };
            store.submit_review(
                id,
                call,
                revision,
                ChatReviewChoice::Deny {
                    reason: Some("use a narrower query".to_owned()),
                    stop: false,
                },
                || Ok(()),
            )?;
            let snapshot = drive_to_boundary(&store, id, &rules, &executor, &results).await?;
            let ChatState::AwaitingDisclosure { revision, .. } = snapshot.status.state else {
                panic!("execution denial must still ask before sharing its reason")
            };
            store.submit_review(id, call, revision, ChatReviewChoice::Share, || Ok(()))?;
            let snapshot = drive_to_boundary(&store, id, &rules, &executor, &results).await?;
            let record = snapshot.call(call)?;
            assert!(
                record
                    .local_text()
                    .unwrap_or_default()
                    .contains("use a narrower query")
            );
            assert!(
                record
                    .model_reply
                    .as_ref()
                    .unwrap()
                    .message
                    .content
                    .contains("use a narrower query")
            );

            // 2. Deny output sharing and continue with a reason. The reason stays
            // with the user-visible decision, not in the model's withheld notice.
            let enabled = rules.propose_shell_rule(
                None,
                "if { $request | is Execution } { permit }".parse()?,
                None,
            )?;
            rules.review_rule(&enabled.id, 1, true)?;
            let id = create_chat(&store, "Deny output")?;
            let call = propose_commands(&store, id, &["echo hello"])?[0];
            let results = store.session(id)?;
            let waiting = drive_to_boundary(&store, id, &rules, &executor, &results).await?;
            let log = OperationAuthorizationDecisionLog::open_shared(rules.decision_log_path())?;
            assert!(
                log.history_for_operation(
                    &waiting.call(call)?.stages[0]
                        .restored()
                        .stage
                        .operation_name
                )?
                .is_empty()
            );
            let ChatState::AwaitingDisclosure { revision, .. } = waiting.status.state else {
                panic!("expected output review, got {:?}", waiting.status.state)
            };
            store.submit_review(
                id,
                call,
                revision,
                ChatReviewChoice::Deny {
                    reason: Some("contains internal names".to_owned()),
                    stop: false,
                },
                || Ok(()),
            )?;
            let snapshot = drive_to_boundary(&store, id, &rules, &executor, &results).await?;
            let record = snapshot.call(call)?;
            assert!(matches!(record.disclosure, ChatGate::Denied));
            assert_eq!(
                record.model_reply.as_ref().unwrap().message.content,
                "Output withheld by policy"
            );
            assert!(
                !facet_json::to_string(&snapshot.clone().visible_to(Agent))?
                    .contains("contains internal names")
            );
            assert!(
                facet_json::to_string(&snapshot.clone().visible_to(User))?
                    .contains("contains internal names")
            );

            // 3. Deny and stop carries the reason for the user while redacting it
            // from the agent-visible history.
            rules.review_rule(&enabled.id, 1, false)?;
            let id = create_chat(&store, "Deny stop")?;
            let call = propose_commands(&store, id, &["echo hello"])?[0];
            let results = store.session(id)?;
            let waiting = drive_to_boundary(&store, id, &rules, &executor, &results).await?;
            let ChatState::AwaitingApproval { revision, .. } = waiting.status.state else {
                panic!("expected tool review")
            };
            store.submit_review(
                id,
                call,
                revision,
                ChatReviewChoice::Deny {
                    reason: Some("wrong account selected".to_owned()),
                    stop: true,
                },
                || Ok(()),
            )?;
            let snapshot = store.snapshot(id)?;
            assert!(matches!(snapshot.status.state, ChatState::Cancelled));
            assert!(
                !facet_json::to_string(&snapshot.clone().visible_to(Agent))?
                    .contains("wrong account selected")
            );
            assert!(
                facet_json::to_string(&snapshot.clone().visible_to(User))?
                    .contains("wrong account selected")
            );
            Ok(())
        })
        .await
}

#[tokio::test]
async fn deferred_permit_review_deny_and_continue_withholds_result_with_reason() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let rules = AgentApprovalStore::new(dir.path().into());
    let store = rules.chats();
    let id = create_chat(&store, "Deferred deny")?;
    enable_disclosure(&rules, AgentApprovalRule::Allow)?;
    let call = propose_commands(&store, id, &["echo hello"])?[0];
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            );
            let results = store.session(id)?;
            let snapshot = drive_to_boundary(&store, id, &rules, &executor, &results).await?;
            let ChatState::AwaitingApproval { revision, .. } = snapshot.status.state else {
                panic!(
                    "expected the command review, got {:?}",
                    snapshot.status.state
                )
            };
            approve_pending_once(
                &store,
                &rules,
                id,
                call,
                revision,
                vec![0],
                AgentApprovalRule::Allow,
            )?;
            let snapshot = drive_to_boundary(&store, id, &rules, &executor, &results).await?;
            let ChatState::AwaitingDisclosure { revision, .. } = snapshot.status.state else {
                panic!(
                    "expected deferred post-run review, got {:?}",
                    snapshot.status.state
                )
            };
            store.submit_review(
                id,
                call,
                revision,
                ChatReviewChoice::Deny {
                    reason: Some("use show instead".to_owned()),
                    stop: false,
                },
                || Ok(()),
            )?;
            let snapshot = drive_to_boundary(&store, id, &rules, &executor, &results).await?;
            let record = snapshot.call(call)?;
            assert!(matches!(record.outcome, ChatOutcome::Succeeded(_)));
            assert!(matches!(record.disclosure, ChatGate::Denied));
            assert_eq!(
                record.model_reply.as_ref().unwrap().message.content,
                "Output withheld by policy"
            );
            assert!(
                !facet_json::to_string(&snapshot.clone().visible_to(Agent))?
                    .contains("use show instead")
            );
            assert!(
                facet_json::to_string(&snapshot.clone().visible_to(User))?
                    .contains("use show instead")
            );
            Ok(())
        })
        .await
}

#[tokio::test]
async fn pipeline_approval_output_sharing_override_works_without_overriding_hard_deny() -> Result<()>
{
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            );
            let run = async |tool_result: AgentApprovalRule, sharing: AgentApprovalRule| {
                let dir = tempfile::tempdir()?;
                let rules = AgentApprovalStore::new(dir.path().into());
                let store = rules.chats();
                enable_disclosure(&rules, tool_result)?;
                let id = create_chat(&store, "Override")?;
                let call = propose_commands(&store, id, &["echo sample"])?[0];
                let results = store.session(id)?;
                let waiting = drive_to_boundary(&store, id, &rules, &executor, &results).await?;
                let ChatState::AwaitingApproval { revision, .. } = waiting.status.state else {
                    panic!(
                        "echo should ask for approval, got {:?}",
                        waiting.status.state
                    )
                };
                approve_pending_once(&store, &rules, id, call, revision, vec![], sharing)?;
                drive_to_boundary(&store, id, &rules, &executor, &results).await
            };

            // A review override to Ask beats a configured Allow for sharing.
            let snapshot = run(AgentApprovalRule::Allow, AgentApprovalRule::Ask).await?;
            assert!(matches!(
                snapshot.status.state,
                ChatState::AwaitingDisclosure { .. }
            ));

            // A review override to Allow avoids the configured Ask.
            let snapshot = run(AgentApprovalRule::Ask, AgentApprovalRule::Allow).await?;
            assert!(!matches!(
                snapshot.status.state,
                ChatState::AwaitingDisclosure { .. }
            ));
            assert!(matches!(snapshot.calls[0].disclosure, ChatGate::Allowed));

            // A hard Deny cannot be overridden by the review.
            let snapshot = run(AgentApprovalRule::Deny, AgentApprovalRule::Allow).await?;
            assert!(!matches!(
                snapshot.status.state,
                ChatState::AwaitingDisclosure { .. }
            ));
            assert!(matches!(snapshot.calls[0].disclosure, ChatGate::Denied));
            Ok(())
        })
        .await
}

#[tokio::test]
async fn failed_pipeline_diagnostics_follow_the_result_sharing_rules() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            );
            for (rule, allowance) in [
                (AgentApprovalRule::Allow, 4096),
                (AgentApprovalRule::Ask, 4096),
                (AgentApprovalRule::Deny, 4096),
                (AgentApprovalRule::Allow, 16),
            ] {
                let dir = tempfile::tempdir()?;
                let rules = AgentApprovalStore::new(dir.path().into());
                let store = rules.chats();
                rules.enable_test_reads()?;
                enable_disclosure(&rules, rule)?;
                rules.update_settings(|settings| {
                    settings.max_result_tokens = allowance;
                    settings.unknown_context_tokens = allowance;
                })?;
                let id = create_chat(&store, "Diagnostic")?;
                let call = propose_commands(&store, id, &["echo not-json | from json"])?[0];
                let results = store.session(id)?;
                let snapshot = drive_to_boundary(&store, id, &rules, &executor, &results).await?;
                let record = snapshot.call(call)?;
                let diagnostic = record.local_text().unwrap_or_default();
                assert!(
                    diagnostic.contains("decoding JSON") || diagnostic.contains("Command failed"),
                    "{diagnostic}"
                );
                match rule {
                    AgentApprovalRule::Ask => {
                        let ChatState::AwaitingDisclosure { revision, .. } = snapshot.status.state
                        else {
                            panic!(
                                "expected a sharing review for the failure, got {:?}",
                                snapshot.status.state
                            )
                        };
                        store.submit_review(id, call, revision, ChatReviewChoice::Share, || {
                            Ok(())
                        })?;
                        let snapshot =
                            drive_to_boundary(&store, id, &rules, &executor, &results).await?;
                        let reply = snapshot
                            .call(call)?
                            .model_reply
                            .as_ref()
                            .unwrap()
                            .message
                            .content
                            .clone();
                        assert_eq!(reply.trim_end(), diagnostic.trim_end());
                    }
                    AgentApprovalRule::Allow if allowance == 4096 => {
                        let reply = record.model_reply.as_ref().unwrap().message.content.clone();
                        assert_eq!(reply.trim_end(), diagnostic.trim_end());
                    }
                    AgentApprovalRule::Deny => {
                        assert!(matches!(record.disclosure, ChatGate::Denied));
                        assert_eq!(
                            record.model_reply.as_ref().unwrap().message.content,
                            "Output withheld by policy"
                        );
                    }
                    AgentApprovalRule::Allow => {
                        let reply = record.model_reply.as_ref().unwrap().message.content.clone();
                        assert!(reply.contains("allowance 16 tokens"), "{reply}");
                        // Failed command output is not retained as a typed saved
                        // result, so the notice reports that no handle exists.
                        assert!(reply.contains("Typed result unavailable"), "{reply}");
                        assert!(!reply.contains("decoding JSON"), "{reply}");
                    }
                }
            }
            Ok(())
        })
        .await
}

#[tokio::test]
async fn max_tokens_ceiling_asks_then_runs_under_an_any_arguments_permit() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let rules = AgentApprovalStore::new(dir.path().into());
    let store = rules.chats();
    let id = create_chat(&store, "Ceiling")?;
    // Admit the setup and lookup stages. The higher ceiling still needs
    // its own execution grant even when disclosure is permitted.
    let mut setup = Vec::new();
    for name in ["echo", "tool-result show"] {
        setup.push(ShellRuleExpression::for_operation_decision(
            &AgentShellCommand::resolve(name)?.canonical_operation_name(),
            None,
            AgentApprovalRule::Allow,
        )?);
    }
    rules.enable_shell_rules(setup)?;
    enable_disclosure(&rules, AgentApprovalRule::Allow)?;
    rules.update_settings(|settings| {
        settings.max_result_tokens = 100;
        settings.unknown_context_tokens = 100_000;
    })?;
    store.append(
        id,
        None,
        User,
        ChatChange::Limits(ChatLimits {
            context_tokens: Some(100_000),
            share_tokens: None,
            ..Default::default()
        }),
    )?;
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            );
            let results = store.session(id)?;
            // Save a result larger than the default sharing limit, then request a
            // larger ceiling twice in the same batch.
            let large = "row ".repeat(400);
            let command = "tool-result show 0 | as --max-tokens 50000";
            let calls =
                propose_commands(&store, id, &[&format!("echo '{large}'"), command, command])?;
            let first = drive_to_boundary(&store, id, &rules, &executor, &results).await?;
            assert!(results.get(0).is_ok());
            let ChatState::AwaitingApproval { revision, .. } = first.status.state else {
                panic!(
                    "expected the max-tokens ceiling to require review, got {:?}",
                    first.status.state
                )
            };
            store.submit_review(
                id,
                calls[1],
                revision,
                ChatReviewChoice::Deny {
                    reason: None,
                    stop: false,
                },
                || Ok(()),
            )?;
            let second = drive_to_boundary(&store, id, &rules, &executor, &results).await?;
            let ChatState::AwaitingApproval { .. } = second.status.state else {
                panic!(
                    "the second ceiling request should also require review, got {:?}",
                    second.status.state
                )
            };
            let stage = second
                .call(calls[2])?
                .stages
                .iter()
                .map(ChatReviewStage::restored)
                .find(|stage| stage.stage.command == "as")
                .expect("expected an as stage");
            OperationAuthorizationDecisionLog::open_shared(rules.decision_log_path())?
                .record_decision(OperationAuthorizationDecisionResponse::permit(
                    OperationAuthorizationPermitDetails {
                        pipeline_match: None,
                        resource_grants: Vec::new(),
                        granted_by: None,
                        review_tx_id: None,
                        delegatable: false,
                        permit_id: OperationAuthorizationPermitDetails::new_permit_id(),
                        operation: stage.stage.operation_name.clone(),
                        granted_at: jiff::Timestamp::now(),
                        grant_timespan: None,
                        execution_timeout: None,
                        max_uses: None,
                        scope: OperationAuthorizationScope::GlobalForOrigin(Agent),
                        argument_match: OperationAuthorizationArgumentMatch::AnyArguments,
                        approved_subspace_snapshot: stage.stage.subspace_snapshot(),
                        rule_id: None,
                        note: Some("Allow as --max-tokens in this test".to_owned()),
                    },
                ))?;
            store.submit_review(
                id,
                calls[2],
                match second.status.state {
                    ChatState::AwaitingApproval { revision, .. } => revision,
                    _ => unreachable!(),
                },
                ChatReviewChoice::Retry,
                || Ok(()),
            )?;
            let shared = drive_to_boundary(&store, id, &rules, &executor, &results).await?;
            let record = shared.call(calls[2])?;
            let reply = record.model_reply.as_ref().unwrap().message.content.clone();
            assert!(
                reply.len() > 400,
                "expected the permit to share more than the default result limit: {} bytes",
                reply.len()
            );
            Ok(())
        })
        .await
}

#[tokio::test]
async fn too_large_notice_reports_measurements_and_context_aware_guidance() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            );
            for (context_window, fits_headroom) in [(Some(100_000), true), (Some(1_000), false)] {
                let dir = tempfile::tempdir()?;
                let rules = AgentApprovalStore::new(dir.path().into());
                let store = rules.chats();
                rules.update_settings(|settings| {
                    settings.max_result_tokens = 10;
                    settings.unknown_context_tokens = 10;
                })?;
                let id = create_chat(&store, "Too large")?;
                rules.enable_test_reads()?;
                enable_disclosure(&rules, AgentApprovalRule::Allow)?;
                store.append(
                    id,
                    None,
                    User,
                    ChatChange::Limits(ChatLimits {
                        context_tokens: context_window,
                        share_tokens: Some(10),
                        ..Default::default()
                    }),
                )?;
                let value = "line ".repeat(800);
                let call = propose_commands(&store, id, &[&format!("echo '{value}'")])?[0];
                let results = store.session(id)?;
                let snapshot = drive_to_boundary(&store, id, &rules, &executor, &results).await?;
                let record = snapshot.call(call)?;
                let sent = record.model_reply.as_ref().unwrap().message.content.clone();
                let (allowance, headroom) =
                    record.withheld_budget.expect("expected a withheld result");
                let actual_tokens = (record.local_text().unwrap().len() as u64).div_ceil(4);
                assert_eq!(allowance, 10.min(headroom));
                assert!(
                    sent.contains(&format!("about {actual_tokens} tokens")),
                    "{sent}"
                );
                assert!(
                    sent.contains(&format!("allowance {allowance} tokens")),
                    "{sent}"
                );
                assert!(
                    sent.contains(&format!("headroom is {headroom} tokens")),
                    "{sent}"
                );
                if fits_headroom {
                    assert!(actual_tokens <= headroom);
                    assert!(sent.contains("as text"), "{sent}");
                    assert!(sent.contains("as --max-tokens"), "{sent}");
                } else {
                    assert!(actual_tokens > headroom);
                    assert!(
                        sent.contains("exceeds the remaining runner context headroom"),
                        "{sent}"
                    );
                    assert!(!sent.contains("as --max-tokens"), "{sent}");
                }
            }
            Ok(())
        })
        .await
}

#[tokio::test]
async fn refinement_requires_approval_to_save_a_scoped_rule() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let rules = AgentApprovalStore::new(dir.path().into());
    let store = rules.chats();
    let id = create_chat(&store, "Refinement")?;
    let records_before = rules.load()?.rule_records().len();
    let command = "safety rule add --command echo --exact-arguments hello --action deny";
    let call = propose_commands(&store, id, &[command])?[0];
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            );
            let results = store.session(id)?;
            let waiting = drive_to_boundary(&store, id, &rules, &executor, &results).await?;
            let ChatState::AwaitingApproval { revision, .. } = waiting.status.state else {
                panic!(
                    "safety rule add must be approved before writing rules, got {:?}",
                    waiting.status.state
                )
            };
            assert_eq!(rules.load()?.rule_records().len(), records_before);
            approve_pending_once(
                &store,
                &rules,
                id,
                call,
                revision,
                vec![],
                AgentApprovalRule::Allow,
            )?;
            let snapshot = drive_to_boundary(&store, id, &rules, &executor, &results).await?;
            let record = snapshot.call(call)?;
            assert!(
                matches!(record.outcome, ChatOutcome::Succeeded(_)),
                "{:?}",
                record.outcome
            );
            let policy = rules.load()?;
            assert!(
                policy
                    .shell_rules()
                    .iter()
                    .all(|rule| rule.id.as_str().starts_with("built-in:"))
            );
            assert_eq!(policy.rule_records().len(), records_before + 1);
            let proposal = policy
                .rule_records()
                .iter()
                .find(|record| {
                    record.current.state == crate::AgentRuleState::DisabledAwaitingReview
                })
                .expect("expected a saved proposal awaiting review");
            let crate::AgentRuleDefinition::Shell { expression, .. } = &proposal.current.definition
            else {
                panic!("expected a shell rule proposal")
            };
            assert!(expression.as_str().contains("hello"));
            assert!(expression.as_str().contains("deny"));
            Ok(())
        })
        .await
}

#[tokio::test]
async fn approved_path_resumes_inside_selected_branches_and_agent_blocks() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let rules = AgentApprovalStore::new(dir.path().join("config"));
    let store = rules.chats();
    rules.enable_test_reads()?;
    enable_disclosure(&rules, AgentApprovalRule::Allow)?;
    std::fs::write(dir.path().join("sample"), "resumed content")?;
    let read = format!("open $(path join '{}' sample) | read", dir.path().display());
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            );
            let nested = format!(
                "echo before; if {{ value false }} {{ echo wrong }} \
                 {{ run-as agent {{ echo start; {read} }} }}"
            );
            let hidden = format!("if {{ value true | hide }} {{ {read}; echo private }}");
            for (source, expected, is_hidden) in [
                (
                    format!("if {{ value true }} {{ {read} }} {{ echo wrong }}"),
                    "resumed content",
                    false,
                ),
                (
                    format!("run-as agent {{ {read} }}"),
                    "resumed content",
                    false,
                ),
                (nested, "resumed content", false),
                (
                    format!("if {{ {read} }} {{ echo chosen }}"),
                    "chosen",
                    false,
                ),
                (hidden, "private", true),
            ] {
                let id = create_chat(&store, "Nested approval")?;
                let call = propose_commands(&store, id, &[&source])?[0];
                let results = store.session(id)?;
                let pending = drive_to_boundary(&store, id, &rules, &executor, &results).await?;
                let ChatState::AwaitingApproval { revision, .. } = pending.status.state else {
                    panic!(
                        "Expected concrete review for {source}: {:?}",
                        pending.call(call)?.outcome
                    );
                };
                let binding = pending
                    .call(call)?
                    .binding
                    .as_ref()
                    .expect("open should be stopped at the concrete path");
                assert_eq!(binding.stage.review.stage.command, "open");
                approve_pending_once(
                    &store,
                    &rules,
                    id,
                    call,
                    revision,
                    vec![],
                    AgentApprovalRule::Allow,
                )
                .wrap_err_with(|| format!("Approving the bound path in {source}"))?;
                let completed = drive_to_boundary(&store, id, &rules, &executor, &results)
                    .await
                    .wrap_err_with(|| format!("Resuming {source}"))?;
                let ChatOutcome::Succeeded(text) = &completed.call(call)?.outcome else {
                    panic!("{source}: {:?}", completed.call(call)?.outcome);
                };
                let (_, output) = results.for_call(call)?.expect("resumed tool output");
                assert_eq!(
                    output.peek_facet().unwrap().as_str(),
                    Some(expected),
                    "{source}"
                );
                assert_eq!(
                    output.provenance().has_hidden_content(),
                    is_hidden,
                    "{source}"
                );
                if is_hidden {
                    assert!(output.provenance().predicate_tainted);
                    assert!(!text.contains(expected));
                }
            }

            let id = create_chat(&store, "Pending branch operand")?;
            let source = format!("echo before | if {{ {read} }} {{ echo }}");
            let call = propose_commands(&store, id, &[&source])?[0];
            let results = store.session(id)?;
            let stopped = drive_to_boundary(&store, id, &rules, &executor, &results).await?;
            let outcome = &stopped.call(call)?.outcome;
            assert!(
                matches!(outcome, ChatOutcome::Failed(message)
                    if message.contains("Cannot suspend an if condition")),
                "{source}: {outcome:?}"
            );
            assert!(results.for_call(call)?.is_none());
            eyre::Ok(())
        })
        .await
}

#[tokio::test]
async fn review_respond_authenticates_and_bounds_supervisors() -> Result<()> {
    use crate::CommandProfileId;
    use crate::review_respond_cli::ReviewRespondArgs;
    use cloud_terrastodon_execution::CallerPrincipal;
    use cloud_terrastodon_execution::OperationAuthorizationScopeContext;
    use cloud_terrastodon_execution::ReviewResponseDraft;
    use jiff::Timestamp;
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
            for (decision, supervisor, save) in [
                ("deny", false, false),
                ("permit", false, false),
                ("permit", true, false),
                ("deny", false, true),
            ] {
                let id = create_chat(&store, "Review")?;
                let call = propose_commands(&store, id, &["echo hello"])?[0];
                let waiting =
                    drive_to_boundary(&store, id, &rules, &executor, &store.session(id)?).await?;
                let ChatState::AwaitingApproval { revision, .. } = waiting.status.state else {
                    panic!("Expected review")
                };
                let args = || ReviewRespondArgs {
                    chat_id: id,
                    call_id: call,
                    revision,
                    decision: decision.into(),
                    scope: None,
                    argument_match: None,
                    max_uses: None,
                    grant_timespan: None,
                    output_disclosure: None,
                    note: None,
                    delegatable: false,
                    reason: None,
                    continuation: None,
                    save_deny_stage: save.then_some(1),
                    match_argument: if save { vec!["text".into()] } else { vec![] },
                    all_commands: false,
                    or_match_argument: vec![],
                    rule_until: None,
                    include_denial_rule: false,
                    disclosure_arguments: None,
                    save_disclosure_rule: None,
                };
                let agent = |chat_id: String| {
                    executor
                        .with_scope_context(
                            OperationAuthorizationScopeContext::default()
                                .with_thread_id(chat_id.clone()),
                        )
                        .with_caller(CallerPrincipal::AgentChat { chat_id })
                };
                assert!(args().invoke(&agent(id.to_string()), &rules).is_err());
                let supervisor_id = create_chat(&store, "Supervisor")?;
                let reviewer = if supervisor {
                    agent(supervisor_id.to_string())
                } else {
                    executor.clone()
                };
                let mut debit = None;
                if supervisor {
                    for (identity, reason) in [
                        ("malformed-id".to_owned(), "Invalid supervisor chat ID"),
                        (
                            AgentChatThreadId::new().to_string(),
                            "Reading supervisor chat",
                        ),
                    ] {
                        let failure = args()
                            .invoke(&agent(identity), &rules)
                            .expect_err("a supervisor must have a readable chat");
                        assert!(format!("{failure:#}").contains(reason), "{failure:#}");
                    }
                    assert!(args().invoke(&reviewer, &rules).is_err());
                    let request = waiting.call(call)?.stages[0]
                        .restored()
                        .stage
                        .to_decision_request(Agent, waiting.review_scope(call));
                    let ReviewResponseDraft::Permit(draft) =
                        ReviewResponseDraft::allow_once(&request)?
                    else {
                        panic!("expected a permit");
                    };
                    let mut parent = draft.into_permit_details(&request, Timestamp::now())?;
                    parent.scope = OperationAuthorizationScope::Thread(supervisor_id.to_string());
                    parent.delegatable = true;
                    let permit_id = parent.permit_id;
                    debit = Some(permit_id);
                    let log =
                        OperationAuthorizationDecisionLog::open_shared(rules.decision_log_path())?;
                    log.record_decision(OperationAuthorizationDecisionResponse::permit(parent))?;
                    let set_profile = |profile| {
                        store.append(
                            supervisor_id,
                            None,
                            User,
                            ChatChange::Permissions { profile },
                        )
                    };
                    let explicit = CommandProfileId::new("confirm")?;
                    rules.create_profile(explicit.clone(), None)?;
                    let record = rules.propose_rule(
                        &explicit,
                        None,
                        "if { $request | is Execution } { require-review }".parse()?,
                        None,
                    )?;
                    rules.review_profile_rule(&explicit, &record.id, 1, true)?;
                    set_profile(explicit)?;
                    let failure = args()
                        .invoke(&reviewer, &rules)
                        .expect_err("a standing grant cannot override require-review");
                    assert!(
                        format!("{failure:#}").contains("Supervisor requires approval"),
                        "{failure:#}"
                    );
                    set_profile(CommandProfileId::default())?;

                    let restriction = format!(
                        "if {{ $request.caller.chat_id | is '\"{supervisor_id}\"' }} \
                         {{ deny --reason \"restricted reviewer\" }}"
                    )
                    .parse::<ShellRuleExpression>()?;
                    let policy = rules.enable_shell_rules(vec![restriction.clone()])?;
                    let failure = args()
                        .invoke(&reviewer, &rules)
                        .expect_err("the supervisor's own rule must apply");
                    assert!(
                        format!("{failure:#}").contains("restricted reviewer"),
                        "{failure:#}"
                    );
                    let record = policy
                        .rule_records()
                        .iter()
                        .find(|record| {
                            record.current.definition.shell_expression() == Some(&restriction)
                        })
                        .expect("enabled supervisor rule");
                    rules.review_rule(&record.id, record.current.revision, false)?;
                    let mut escalation = args();
                    escalation.scope = Some(crate::RuleDecisionScopeArg::Global);
                    assert!(escalation.invoke(&reviewer, &rules).is_err());
                    assert_eq!(log.usage_count(permit_id)?, 0);
                }
                if save {
                    assert!(
                        args()
                            .invoke(&agent(supervisor_id.to_string()), &rules)
                            .is_err()
                    );
                    let mut stale = args();
                    stale.revision += 1;
                    let before = rules.load()?.rule_records().len();
                    assert!(stale.invoke(&reviewer, &rules).is_err());
                    assert_eq!(rules.load()?.rule_records().len(), before);
                }
                if decision == "permit" && !supervisor {
                    use cloud_terrastodon_execution::PermitResponseDraft;
                    let request = waiting.call(call)?.stages[0]
                        .restored()
                        .stage
                        .to_decision_request(Agent, waiting.review_scope(call));
                    let ReviewResponseDraft::Permit(draft) =
                        ReviewResponseDraft::allow_once(&request)?
                    else {
                        panic!("Expected permit")
                    };
                    let mut permit = draft.into_permit_details(&request, Timestamp::now())?;
                    permit.review_tx_id = Some(PermitResponseDraft::transaction_id(
                        &id.to_string(),
                        &call.to_string(),
                        revision,
                        0,
                    ));
                    let choice = ChatReviewChoice::Run {
                        granted: vec![0],
                        sharing: AgentApprovalRule::Allow,
                        deferred: vec![],
                    };
                    let before =
                        OperationAuthorizationDecisionLog::open(rules.decision_log_path())?
                            .revision();
                    let interrupted = store.submit_review(id, call, revision, choice, || {
                        OperationAuthorizationDecisionLog::open(rules.decision_log_path())?
                            .record_reviewed_decision(
                                &request,
                                OperationAuthorizationDecisionResponse::permit(permit),
                                &CallerPrincipal::Human,
                                &[],
                            )?;
                        Err(eyre::eyre!("Interrupted before chat append"))
                    });
                    assert!(interrupted.is_err());
                    assert_eq!(
                        OperationAuthorizationDecisionLog::open(rules.decision_log_path())?
                            .revision(),
                        before + 1
                    );
                    args().invoke(&reviewer, &rules)?;
                    assert_eq!(
                        OperationAuthorizationDecisionLog::open(rules.decision_log_path())?
                            .revision(),
                        before + 1
                    );
                } else {
                    args().invoke(&reviewer, &rules)?;
                }
                if let Some(parent) = debit {
                    let log =
                        OperationAuthorizationDecisionLog::open_shared(rules.decision_log_path())?;
                    assert_eq!(log.usage_count(parent)?, 1);
                    let reloaded =
                        OperationAuthorizationDecisionLog::open(rules.decision_log_path())?;
                    assert_eq!(reloaded.usage_count(parent)?, 1);
                    assert_eq!(store.history(id)?.last().unwrap().actor, Agent);
                    let request = waiting.call(call)?.stages[0]
                        .restored()
                        .stage
                        .to_decision_request(Agent, reviewer.scope_context().clone());
                    assert!(matches!(
                        log.inspect_at(&request, jiff::Timestamp::now())?,
                        cloud_terrastodon_execution::OperationAuthorizationDecision::Ask(_)
                    ));
                }
                if save {
                    let next = create_chat(&store, "Matching call")?;
                    let blocked = propose_commands(&store, next, &["echo hello"])?[0];
                    let snapshot =
                        drive_to_boundary(&store, next, &rules, &executor, &store.session(next)?)
                            .await?;
                    let reason = snapshot.call(blocked)?.local_text().unwrap_or_default();
                    assert!(reason.contains("Denied"), "{reason}");
                    let mut record = snapshot.call(blocked)?.clone();
                    let results = store.session(next)?;
                    let policy = snapshot.policy(&rules)?;
                    assert!(record.denial_with_rule(&policy).is_some(), "{reason}");
                    let visible = snapshot.clone().visible_to(Agent);
                    let denied = &visible.call(blocked)?.stages[0].review.evaluation;
                    assert!(denied.denial_rule.is_none() && denied.decision_reason.is_none());
                    let (notice, _) =
                        record.model_text(&results, 4096, 4096, false, Some(&policy))?;
                    assert!(notice.contains("denied"));
                    assert!(!notice.contains("Rule definition"));
                    let (message, _) =
                        record.model_text(&results, 4096, 4096, true, Some(&policy))?;
                    assert!(message.contains("Denied"));
                    assert!(!message.contains("Rule definition"));
                    record.review = Some(ChatReviewChoice::ShareDenialRule);
                    record.disclosure = ChatGate::Approved;
                    let (full, _) = record.model_text(&results, 4096, 4096, true, Some(&policy))?;
                    assert!(full.contains("Rule definition"));
                    let mut changed = record.clone();
                    changed.stages[0]
                        .review
                        .evaluation
                        .denial_rule
                        .as_mut()
                        .unwrap()
                        .source_sha256
                        .clear();
                    assert_eq!(
                        changed
                            .model_text(&results, 4096, 4096, true, Some(&policy))?
                            .0,
                        message
                    );
                    assert_eq!(
                        record
                            .model_text(&results, 4096, 4096, false, Some(&policy))?
                            .0,
                        notice
                    );
                    assert!(!matches!(
                        snapshot.status.state,
                        ChatState::AwaitingApproval { .. }
                    ));
                }
                assert!(!matches!(
                    store.snapshot(id)?.status.state,
                    ChatState::AwaitingApproval { .. }
                ));
            }
            eyre::Ok(())
        })
        .await
}

#[tokio::test]
async fn review_respond_saves_and_enables_disclosure_rule_for_prepare_errors() -> Result<()> {
    use crate::DisclosureRuleScope;
    use crate::review_respond_cli::ReviewRespondArgs;
    use cloud_terrastodon_execution::CallerPrincipal;
    use cloud_terrastodon_execution::OperationAuthorizationScopeContext;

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
            let id = create_chat(&store, "Prepare rejection rule")?;
            let call = propose_commands(&store, id, &["help shell | head -50"])?[0];
            let waiting =
                drive_to_boundary(&store, id, &rules, &executor, &store.session(id)?).await?;
            let ChatState::AwaitingDisclosure { revision, .. } = waiting.status.state else {
                panic!("Expected disclosure review, got {:?}", waiting.status.state);
            };

            let make_args = |decision: &str, reason: Option<&str>| ReviewRespondArgs {
                chat_id: id,
                call_id: call,
                revision,
                decision: decision.into(),
                scope: None,
                argument_match: None,
                max_uses: None,
                grant_timespan: None,
                output_disclosure: None,
                note: None,
                delegatable: false,
                reason: reason.map(str::to_owned),
                continuation: None,
                save_deny_stage: None,
                match_argument: vec![],
                all_commands: false,
                or_match_argument: vec![], rule_until: None, include_denial_rule: false, disclosure_arguments: None,
                save_disclosure_rule: Some(DisclosureRuleScope::PrepareErrors),
            };

            // Non-human callers cannot save disclosure rules.
            let agent = executor
                .with_scope_context(
                    OperationAuthorizationScopeContext::default().with_thread_id(id.to_string()),
                )
                .with_caller(CallerPrincipal::AgentChat {
                    chat_id: id.to_string(),
                });
            assert!(make_args("permit", None).invoke(&agent, &rules).is_err());

            // Human shares the rejection and saves an enabled prepare-errors rule atomically.
            make_args("permit", None).invoke(&executor, &rules)?;
            let updated = store.snapshot(id)?;
            assert_eq!(updated.call(call)?.disclosure, ChatGate::Approved);

            // Subsequent prepare error in another chat is automatically disclosed without blocking.
            let next_id = create_chat(&store, "Next prepare rejection")?;
            let next_call = propose_commands(&store, next_id, &["nonexistent-cmd --bad"])?[0];
            let next_state = drive_to_boundary(
                &store,
                next_id,
                &rules,
                &executor,
                &store.session(next_id)?,
            )
            .await?;
            assert!(
                !matches!(next_state.status.state, ChatState::AwaitingDisclosure { .. }),
                "Saved prepare-errors rule should auto-disclose subsequent prepare rejections: {:?}",
                next_state.status.state
            );
            assert_eq!(next_state.call(next_call)?.disclosure, ChatGate::Allowed);

            // Reject saving a disclosure rule on an execution review.
            let exec_chat = create_chat(&store, "Exec review")?;
            let exec_call = propose_commands(&store, exec_chat, &["echo hello"])?[0];
            let exec_waiting = drive_to_boundary(
                &store,
                exec_chat,
                &rules,
                &executor,
                &store.session(exec_chat)?,
            )
            .await?;
            let ChatState::AwaitingApproval {
                revision: exec_rev, ..
            } = exec_waiting.status.state
            else {
                panic!("Expected execution approval");
            };
            let invalid = ReviewRespondArgs {
                chat_id: exec_chat,
                call_id: exec_call,
                revision: exec_rev,
                decision: "permit".into(),
                scope: None,
                argument_match: None,
                max_uses: None,
                grant_timespan: None,
                output_disclosure: None,
                note: None,
                delegatable: false,
                reason: None,
                continuation: None,
                save_deny_stage: None,
                match_argument: vec![],
                all_commands: false,
                or_match_argument: vec![], rule_until: None, include_denial_rule: false, disclosure_arguments: None,
                save_disclosure_rule: Some(DisclosureRuleScope::PrepareErrors),
            };
            assert!(invalid.invoke(&executor, &rules).is_err());
            eyre::Ok(())
        })
        .await
}
