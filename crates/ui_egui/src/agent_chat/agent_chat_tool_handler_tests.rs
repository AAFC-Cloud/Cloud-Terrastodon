use cloud_terrastodon_shell::CommandProfile;
use super::agent_chat_output_sharing_choice::AgentChatOutputSharingChoice;
use super::agent_chat_pipeline_approval::AgentChatPipelineApproval;
use super::agent_chat_pipeline_permission::AgentChatPipelinePermission;
use super::agent_chat_pipeline_review_action::AgentChatPipelineReviewAction;
use super::agent_chat_reply_stopped::AgentChatReplyStopped;
use super::agent_chat_review::AgentChatReview;
use super::agent_chat_review_decision::AgentChatReviewDecision;
use super::agent_chat_review_reply::AgentChatReviewReply;
use super::agent_chat_tool_handler::AgentChatToolHandler;
use super::agent_chat_tool_result_status::AgentChatToolResultStatus;
use super::agent_chat_turn_event::AgentChatTurnEvent;
use super::agent_tool_result_budget::AgentToolResultBudget;
use super::estimate_text_tokens::estimate_text_tokens;
use crate::gui_work_cache::GuiWorkCache;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_app::OutputFormat;
use cloud_terrastodon_auth::CloudTerrastodonAccountStore;
use cloud_terrastodon_auth::CredentialAuthenticationProvider;
use cloud_terrastodon_auth_cli::AgentAccountSignIn;
use cloud_terrastodon_auth_types::AzureBearerAuthSource;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_cache::WorkCache;
use cloud_terrastodon_execution::AnonymousAuthenticationProvider;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_execution::OperationAuthorizationArgumentMatch;
use cloud_terrastodon_execution::OperationAuthorizationDecisionLog;
use cloud_terrastodon_execution::OperationAuthorizationDecisionResponse;
use cloud_terrastodon_execution::OperationAuthorizationPermitDetails;
use cloud_terrastodon_execution::OperationAuthorizationScope;
use cloud_terrastodon_execution::OperationAuthorizationScopeContext;
use cloud_terrastodon_ollama::OllamaToolHandler;
use cloud_terrastodon_ollama_types::OllamaToolCall;
use cloud_terrastodon_ollama_types::OllamaToolCallFunction;
use cloud_terrastodon_shell::AgentApprovalPolicy;
use cloud_terrastodon_shell::AgentApprovalRule;
use cloud_terrastodon_shell::AgentApprovalStore;
use cloud_terrastodon_shell::AgentApprovalTarget;
use cloud_terrastodon_shell::AgentRuleDefinition;
use cloud_terrastodon_shell::AgentRuleRecord;
use cloud_terrastodon_shell::AgentRuleState;
use cloud_terrastodon_shell::AgentShellCommand;
use cloud_terrastodon_shell::CloudTerrastodonShellExpression;
use cloud_terrastodon_shell::ShellRuleEngine;
use cloud_terrastodon_shell::ShellRuleEntry;
use cloud_terrastodon_shell::ShellRuleExpression;
use cloud_terrastodon_shell::ShellVariables;
use eframe::egui::Context;
use eyre::Result;
use std::sync::Arc;
use std::time::Duration;
use teamy_cancellation::CancellationToken;
use tokio::sync::mpsc;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::sync::mpsc::error::TryRecvError;
use tokio::sync::watch;
use tokio::time::timeout;

fn shell_call(command: &str) -> Result<OllamaToolCall> {
    Ok(OllamaToolCall {
        id: None,
        kind: None,
        function: OllamaToolCallFunction {
            index: 0,
            name: AgentChatToolHandler::NAME.to_owned(),
            arguments: [(
                "command".to_owned(),
                facet_json::from_str(&facet_json::to_string(command)?)?,
            )]
            .into_iter()
            .collect(),
        },
    })
}

#[tokio::test]
async fn account_sign_in_reports_the_windows_launch_decision() -> Result<()> {
    let cancellation = CancellationToken::new();
    timeout(
        Duration::from_secs(5),
        cancellation.with_async_scope(async |scope| {
            let cache = WorkCache::temporary()?;
            let (events, mut received) = mpsc::unbounded_channel();
            let rules = AgentApprovalPolicy::default();
            let handler = AgentChatToolHandler {
                rule_refinement: None,
                thread_id: None,
                rule_store: AgentApprovalStore::new(cache.root().join("agent-chat")),
                decision_log: OperationAuthorizationDecisionLog::in_memory(),
                scope_context: OperationAuthorizationScopeContext::default()
                    .with_thread_id("test-thread")
                    .with_fresh_turn_id(),
                result_budget: AgentToolResultBudget::new(None, rules.settings),
                rules,
                supports_tools: true,
                work_cache: GuiWorkCache::CallerOwned,
                live_authentication: None,
                tool_results: Default::default(),
                events,
                ctx: Context::default(),
            };
            let sign_in = AgentAccountSignIn::new(
                AzureBearerAuthenticationSelection {
                    account_id: "aaaaaaaa-aaaa-4aaa-aaaa-aaaaaaaaaaaa".parse()?,
                    tenant_id: "bbbbbbbb-bbbb-4bbb-bbbb-bbbbbbbbbbbb".parse()?,
                    auth_source: AzureBearerAuthSource::AzureCli,
                },
                true,
                true,
            )?;
            for decision in [Ok(()), Err("Another account operation is running.")] {
                let (result, ()) =
                    tokio::join!(handler.request_account_sign_in(sign_in, &scope), async {
                        let Some(AgentChatTurnEvent::AccountSignIn(request)) =
                            received.recv().await
                        else {
                            panic!("expected approved sign-in to be handed to the window");
                        };
                        assert_eq!(request.sign_in, sign_in);
                        assert!(request.started.send(decision).is_ok());
                    });
                match decision {
                    Ok(()) => {
                        let output = result?;
                        let value = output.peek_facet().unwrap().get::<String>()?;
                        assert!(value.contains("Cloud Terrastodon started sign-in"));
                        assert!(value.contains("confirm in a new message before retrying"));
                    }
                    Err(message) => {
                        let error = result.expect_err("a declined launch must fail the tool");
                        assert_eq!(error.to_string(), message);
                    }
                }
            }
            Ok(())
        }),
    )
    .await?
}

#[tokio::test]
async fn forced_approval_reviews_the_tool_command_and_result_separately() -> Result<()> {
    const COMMAND: &str = "echo 'approval | test' | echo | echo";
    let call = shell_call(COMMAND)?;
    let cancellation = CancellationToken::new();
    timeout(
        Duration::from_secs(5),
        cancellation.with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            );

            for (command_decision, shared, stop_on_denial, outcome) in [
                (None, false, false, "Tool call denied"),
                (None, false, true, ""),
                (Some(false), false, false, "Parsed pipeline denied"),
                (Some(false), false, true, ""),
                (
                    Some(true),
                    false,
                    false,
                    "The command succeeded. The user kept tool result #0 private.",
                ),
                (Some(true), false, true, ""),
                (Some(true), true, false, ""),
            ] {
                let (events, mut received) = mpsc::unbounded_channel();
                let mut rules = AgentApprovalPolicy::default();
                rules.settings = CommandProfile::always_ask().apply_to_settings(rules.settings);
                let handler = AgentChatToolHandler {
                    rule_refinement: None,
                    thread_id: None,
                    rule_store: AgentApprovalStore::new(
                        executor.cache()?.root().join("agent-chat"),
                    ),
                    decision_log: OperationAuthorizationDecisionLog::in_memory(),
                    scope_context: OperationAuthorizationScopeContext::default()
                        .with_thread_id("test-thread")
                        .with_fresh_turn_id(),
                    result_budget: AgentToolResultBudget::new(None, rules.settings),
                    rules,
                    supports_tools: true,
                    work_cache: GuiWorkCache::CallerOwned,
                live_authentication: None,
                    tool_results: Default::default(),
                    events,
                    ctx: Context::default(),
                };
                let (result, ()) = tokio::join!(handler.invoke(&call, &executor), async {
                    let Some(AgentChatTurnEvent::ToolCommand { command, .. }) = received.recv().await
                    else {
                        panic!("expected command transcript entry");
                    };
                    assert_eq!(command, COMMAND);
                    let review = expect_review(
                        &mut received,
                        "Approve Ollama tool · shell_execute",
                        COMMAND,
                    )
                    .await;
                    let tool_decision = match (command_decision, stop_on_denial) {
                        (Some(_), _) => AgentChatReviewDecision::Approve(()),
                        (None, true) => AgentChatReviewDecision::deny_and_stop(None),
                        (None, false) => AgentChatReviewDecision::deny_and_continue(None),
                    };
                    assert!(review.answer.send(tool_decision.into()).is_ok());

                    if let Some(decision) = command_decision {
                        let Some(AgentChatTurnEvent::PipelineReview(mut review)) =
                            received.recv().await
                        else {
                            panic!("expected inline pipeline review");
                        };
                        let decision = match (decision, stop_on_denial) {
                            (true, _) => AgentChatReviewDecision::Approve(
                                AgentChatPipelineApproval::permissions_only(Vec::new()),
                            ),
                            (false, true) => AgentChatReviewDecision::deny_and_stop(None),
                            (false, false) => AgentChatReviewDecision::deny_and_continue(None),
                        };
                        assert!(
                            review
                                .take_actions()
                                .unwrap()
                                .send(AgentChatPipelineReviewAction::Decide(decision))
                                .is_ok()
                        );
                    }
                    if command_decision == Some(true) {
                        let Some(AgentChatTurnEvent::ToolResult(entry)) = received.recv().await
                        else {
                            panic!("expected private result before review");
                        };
                        assert_eq!(entry.index, 0);
                        assert_eq!(entry.status, AgentChatToolResultStatus::AwaitingApproval);
                        assert_eq!(entry.estimated_response_tokens, None);
                        assert!(entry.execution_duration.is_some());
                        assert_eq!(
                            entry.output.peek_facet().unwrap().get::<String>().unwrap(),
                            "approval | test"
                        );
                        let review = expect_review(
                            &mut received,
                            "Share tool result with the model",
                            "Tool result #0 · ≈5 tokens (18 bytes)",
                        )
                        .await;
                        assert_eq!(review.tool_result_index, Some(0));
                        let decision = match (shared, stop_on_denial) {
                            (true, _) => AgentChatReviewDecision::Approve(()),
                            (false, true) => AgentChatReviewDecision::deny_and_stop(None),
                            (false, false) => AgentChatReviewDecision::deny_and_continue(None),
                        };
                        assert!(review.answer.send(decision.into()).is_ok());
                        let Some(AgentChatTurnEvent::ToolResultStatus {
                            index,
                            status,
                            model_text,
                            estimated_response_tokens,
                        }) = received.recv().await
                        else {
                            panic!("expected result decision in transcript");
                        };
                        assert_eq!(index, 0);
                        assert_eq!(
                            status,
                            if shared {
                                AgentChatToolResultStatus::Shared
                            } else {
                                AgentChatToolResultStatus::Withheld
                            }
                        );
                        if stop_on_denial {
                            assert_eq!(model_text, None);
                        } else if shared {
                            assert_eq!(
                                facet_json::from_str::<String>(model_text.as_deref().unwrap())
                                    .unwrap(),
                                "approval | test"
                            );
                        } else {
                            assert_eq!(model_text.as_deref(), Some(outcome));
                        }
                        assert_eq!(
                            estimated_response_tokens,
                            if stop_on_denial {
                                None
                            } else if shared {
                                Some(5)
                            } else {
                                Some(estimate_text_tokens(outcome))
                            }
                        );
                    } else if !stop_on_denial {
                        expect_tool_event(&mut received, outcome).await;
                    }
                });
                if stop_on_denial {
                    assert!(result.unwrap_err().is::<AgentChatReplyStopped>());
                } else if shared {
                    let result: String = facet_json::from_str(&result?)?;
                    assert_eq!(result, "approval | test");
                } else {
                    assert_eq!(result?, outcome);
                }
                assert!(matches!(received.try_recv(), Err(TryRecvError::Empty)));
            }
            Ok(())
        }),
    )
    .await?
}

#[tokio::test]
async fn read_only_thread_denies_prompt_changes_with_a_saved_allow_rule() -> Result<()> {
    let call = shell_call("agent prompt set 'Changed prompt'")?;
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            );
            let rule_store = AgentApprovalStore::new(executor.cache()?.root().join("agent-chat"));
            let prompt_store = rule_store.prompt_store();
            let original = prompt_store.load()?;
            let mut rules =
                rule_store.set(&"agent prompt set".parse()?, AgentApprovalRule::Allow)?;
            rules.settings = CommandProfile::read_only()?.apply_to_settings(rules.settings);
            let (events, mut received) = mpsc::unbounded_channel();
            let handler = AgentChatToolHandler {
                rule_refinement: None,
                thread_id: None,
                rule_store,
                decision_log: OperationAuthorizationDecisionLog::in_memory(),
                scope_context: OperationAuthorizationScopeContext::default()
                    .with_thread_id("test-thread")
                    .with_fresh_turn_id(),
                result_budget: AgentToolResultBudget::new(None, rules.settings),
                rules,
                supports_tools: true,
                work_cache: GuiWorkCache::CallerOwned,
                live_authentication: None,
                tool_results: Default::default(),
                events,
                ctx: Context::default(),
            };
            let mut outcome = cloud_terrastodon_ollama::OllamaToolOutcome::Keep;
            let reply = timeout(Duration::from_secs(5), handler.invoke_classified(&call, &executor, &mut outcome)).await??;
            assert_eq!(outcome, cloud_terrastodon_ollama::OllamaToolOutcome::Invalid);
            assert!(reply.contains("agent prompt set is unavailable in read-only mode"));
            assert_eq!(prompt_store.load()?, original);
            assert!(matches!(
                received.try_recv()?,
                AgentChatTurnEvent::ToolCommand { .. }
            ));
            assert!(matches!(
                received.try_recv()?,
                AgentChatTurnEvent::Tool { .. }
            ));
            assert!(matches!(received.try_recv(), Err(TryRecvError::Empty)));
            Ok(())
        })
        .await
}

#[tokio::test]
async fn an_invalid_projection_returns_field_names_before_pipeline_approval() -> Result<()> {
    let command = "az resource-group list | select subscription_id";
    let call = shell_call(command)?;
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            );
            let (events, mut received) = mpsc::unbounded_channel();
            let rules = AgentApprovalPolicy::default();
            let handler = AgentChatToolHandler {
                rule_refinement: None,
                thread_id: None,
                rule_store: AgentApprovalStore::new(executor.cache()?.root().join("agent-chat")),
                decision_log: OperationAuthorizationDecisionLog::in_memory(),
                scope_context: OperationAuthorizationScopeContext::default()
                    .with_thread_id("test-thread")
                    .with_fresh_turn_id(),
                result_budget: AgentToolResultBudget::new(None, rules.settings),
                rules,
                supports_tools: true,
                work_cache: GuiWorkCache::CallerOwned,
                live_authentication: None,
                tool_results: Default::default(),
                events,
                ctx: Context::default(),
            };
            let reply = timeout(Duration::from_secs(5), handler.invoke(&call, &executor)).await??;
            assert!(reply.contains("select cannot find \"subscription_id\""));
            assert!(reply.contains("\"subscription_name\""));
            assert!(matches!(
                received.try_recv()?,
                AgentChatTurnEvent::ToolCommand { .. }
            ));
            assert!(matches!(
                received.try_recv()?,
                AgentChatTurnEvent::Tool { .. }
            ));
            assert!(matches!(received.try_recv(), Err(TryRecvError::Empty)));
            Ok(())
        })
        .await
}

#[tokio::test]
async fn piped_organization_gets_its_own_agent_review_before_lookup() -> Result<()> {
    let call = shell_call(
        "echo https://dev.azure.com/example | from string as AzureDevOpsOrganizationUrl | azdo org show",
    )?;
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            );
            for stop in [false, true] {
                let (events, mut received) = mpsc::unbounded_channel();
                let rules = AgentApprovalPolicy::default();
                let handler = AgentChatToolHandler {
                    rule_refinement: None,
                    thread_id: None,
                    rule_store: AgentApprovalStore::new(executor.cache()?.root().join("agent-chat")),
                    decision_log: OperationAuthorizationDecisionLog::in_memory(),
                    scope_context: OperationAuthorizationScopeContext::default()
                        .with_thread_id("test-thread")
                        .with_fresh_turn_id(),
                    result_budget: AgentToolResultBudget::new(None, rules.settings),
                    rules,
                    supports_tools: true,
                    work_cache: GuiWorkCache::CallerOwned,
                live_authentication: None,
                    tool_results: Default::default(),
                    events,
                    ctx: Context::default(),
                };
                let review = async {
                    assert!(matches!(received.recv().await, Some(AgentChatTurnEvent::ToolCommand { .. })));
                    assert!(matches!(received.recv().await, Some(AgentChatTurnEvent::PipelineReview(review)) if !review.is_pending()));
                    let Some(AgentChatTurnEvent::PipelineReview(mut concrete)) = received.recv().await else {
                        panic!("expected a second review for the organization");
                    };
                    let decision = if stop {
                        AgentChatReviewDecision::deny_and_stop(None)
                    } else {
                        AgentChatReviewDecision::deny_and_continue(None)
                    };
                    assert!(concrete.take_actions().unwrap().send(AgentChatPipelineReviewAction::Decide(decision)).is_ok());
                };
                let (result, ()) = timeout(Duration::from_secs(5), async {
                    tokio::join!(handler.invoke(&call, &executor), review)
                }).await?;
                if stop {
                    assert!(result.unwrap_err().is::<AgentChatReplyStopped>());
                    assert!(handler.tool_results.get(0).is_err());
                } else {
                    assert!(result?.contains("Input-bound shell command denied"));
                }
            }
            Ok(())
        })
        .await
}

#[tokio::test]
async fn large_tool_result_stays_local_without_a_share_review() -> Result<()> {
    let value = "private rows ".repeat(100);
    let call = shell_call(&format!("echo '{value}'"))?;
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            );
            let (events, mut received) = mpsc::unbounded_channel();
            let mut rules = AgentApprovalPolicy::default();
            rules.settings.max_result_tokens = 256;
            let handler = AgentChatToolHandler {
                rule_refinement: None,
                thread_id: None,
                rule_store: AgentApprovalStore::new(executor.cache()?.root().join("agent-chat")),
                decision_log: OperationAuthorizationDecisionLog::in_memory(),
                scope_context: OperationAuthorizationScopeContext::default()
                    .with_thread_id("test-thread")
                    .with_fresh_turn_id(),
                result_budget: AgentToolResultBudget::new(None, rules.settings),
                rules,
                supports_tools: true,
                work_cache: GuiWorkCache::CallerOwned,
                live_authentication: None,
                tool_results: Default::default(),
                events,
                ctx: Context::default(),
            };
            let sent = timeout(Duration::from_secs(5), handler.invoke(&call, &executor)).await??;
            assert!(!sent.contains("private rows"));
            assert!(sent.contains("256-token sharing allowance"));
            assert!(sent.contains("tool-result show 0 | shape --depth 3"));
            assert!(matches!(
                received.try_recv()?,
                AgentChatTurnEvent::ToolCommand { .. }
            ));
            let AgentChatTurnEvent::PipelineReview(review) = received.try_recv()? else {
                panic!("expected automatic pipeline decisions in history");
            };
            assert!(!review.is_pending());
            let AgentChatTurnEvent::ToolResult(entry) = received.try_recv()? else {
                panic!("expected result");
            };
            let AgentChatToolResultStatus::TooLarge {
                allowance_tokens,
                actual_tokens,
                actual_tokens_capped,
                runner_headroom_tokens,
            } = entry.status
            else {
                panic!("expected the result to be withheld as too large");
            };
            assert_eq!(allowance_tokens, 256);
            assert!(actual_tokens > allowance_tokens);
            assert!(!actual_tokens_capped);
            assert_eq!(runner_headroom_tokens, 2_048);
            assert_eq!(entry.output.peek_facet().unwrap().get::<String>()?, &value);
            assert_eq!(
                entry.estimated_response_tokens,
                Some(estimate_text_tokens(&sent)),
            );
            assert_eq!(
                handler
                    .tool_results
                    .get(0)?
                    .peek_facet()
                    .unwrap()
                    .get::<String>()?,
                &value
            );
            assert!(matches!(received.try_recv(), Err(TryRecvError::Empty)));
            Ok(())
        })
        .await
}

#[tokio::test]
async fn failed_pipeline_diagnostics_follow_the_result_sharing_rules() -> Result<()> {
    let call = shell_call("echo not-json | from json")?;
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            );
            for (rule, allowance, expected_status) in [
                (AgentApprovalRule::Allow, 4096, Some(AgentChatToolResultStatus::Shared)),
                (
                    AgentApprovalRule::Ask,
                    4096,
                    Some(AgentChatToolResultStatus::AwaitingApproval),
                ),
                (
                    AgentApprovalRule::Deny,
                    4096,
                    Some(AgentChatToolResultStatus::Withheld),
                ),
                (AgentApprovalRule::Allow, 16, None),
            ] {
                let (events, mut received) = mpsc::unbounded_channel();
                let mut rules = AgentApprovalPolicy::default();
                rules.set(&AgentApprovalTarget::ToolResult, rule);
                rules.settings.max_result_tokens = allowance;
                rules.settings.unknown_context_tokens = allowance;
                let handler = AgentChatToolHandler {
                    rule_refinement: None,
                    thread_id: None,
                    rule_store: AgentApprovalStore::new(
                        executor.cache()?.root().join("agent-chat"),
                    ),
                    decision_log: OperationAuthorizationDecisionLog::in_memory(),
                    scope_context: OperationAuthorizationScopeContext::default()
                        .with_thread_id("test-thread")
                        .with_fresh_turn_id(),
                    result_budget: AgentToolResultBudget::new(None, rules.settings),
                    rules,
                    supports_tools: true,
                    work_cache: GuiWorkCache::CallerOwned,
                live_authentication: None,
                    tool_results: Default::default(),
                    events,
                    ctx: Context::default(),
                };
                let inspect_events = async {
                    assert!(matches!(
                        received.recv().await,
                        Some(AgentChatTurnEvent::ToolCommand { .. })
                    ));
                    assert!(matches!(
                        received.recv().await,
                        Some(AgentChatTurnEvent::PipelineReview(review)) if !review.is_pending()
                    ));
                    let Some(AgentChatTurnEvent::Tool {
                        message,
                        model_text,
                        estimated_response_tokens,
                        duration,
                        diagnostic,
                    }) = received.recv().await
                    else {
                        panic!("expected the local command failure");
                    };
                    assert!(message.contains("decoding JSON"));
                    assert!(diagnostic.is_some());
                    assert_eq!(model_text, None);
                    assert_eq!(estimated_response_tokens, None);
                    assert_eq!(duration, None);
                    let Some(AgentChatTurnEvent::ToolResult(entry)) = received.recv().await else {
                        panic!("expected a retained command failure");
                    };
                    assert_eq!(entry.index, 0);
                    match expected_status {
                        Some(expected) => assert_eq!(entry.status, expected),
                        None => assert!(
                            matches!(
                                entry.status,
                                AgentChatToolResultStatus::TooLarge {
                                    allowance_tokens: 16,
                                    actual_tokens_capped: false,
                                    runner_headroom_tokens: 16,
                                    ..
                                }
                            ),
                            "unexpected status: {:?}",
                            entry.status
                        ),
                    }
                    if rule == AgentApprovalRule::Ask {
                        assert_eq!(entry.estimated_response_tokens, None);
                        let Some(AgentChatTurnEvent::Review(review)) = received.recv().await else {
                            panic!("expected review before sharing failure details");
                        };
                        assert_eq!(review.tool_result_index, Some(0));
                        assert!(
                            review
                                .answer
                                .send(AgentChatReviewDecision::Approve(()).into())
                                .is_ok()
                        );
                        assert!(matches!(
                            received.recv().await,
                            Some(AgentChatTurnEvent::ToolResultStatus {
                                index: 0,
                                status: AgentChatToolResultStatus::Shared,
                                ..
                            })
                        ));
                    }
                    entry
                };
                let (reply, entry) = timeout(Duration::from_secs(5), async {
                    tokio::join!(handler.invoke(&call, &executor), inspect_events)
                })
                .await?;
                let reply = reply?;
                let diagnostic = entry.output.peek_facet().unwrap().get::<String>()?;
                assert!(diagnostic.contains("Command failed"));
                assert!(
                    diagnostic
                        .lines()
                        .any(|cause| cause.trim() == "decoding JSON")
                );
                assert_eq!(
                    handler
                        .tool_results
                        .get(0)?
                        .peek_facet()
                        .unwrap()
                        .get::<String>()?,
                    diagnostic,
                );
                if matches!(
                    expected_status,
                    Some(
                        AgentChatToolResultStatus::Shared
                            | AgentChatToolResultStatus::AwaitingApproval
                    )
                ) {
                    assert_eq!(reply.trim_end(), diagnostic.trim_end());
                    let used = estimate_text_tokens(&reply);
                    assert_eq!(
                        handler.result_budget.available_tokens(None),
                        (allowance as u64).saturating_sub(used)
                    );
                } else {
                    assert!(reply.starts_with("The command failed."));
                    assert!(!reply.contains("decoding JSON"));
                    assert!(reply.contains("tool result #0") || reply.contains("Tool result #0"));
                    assert_eq!(handler.result_budget.available_tokens(None), allowance as u64);
                    if rule == AgentApprovalRule::Allow {
                        assert!(reply.contains("runner context headroom"));
                        assert!(reply.contains("shape"));
                    }
                }
                assert!(matches!(received.try_recv(), Err(TryRecvError::Empty)));
            }
            Ok(())
        })
        .await
}

#[tokio::test]
async fn shared_azure_schema_requires_both_selectors_for_agents() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            )
            .with_origin(ExecutionOrigin::Agent);
            for (command, reason) in [
                ("az rg list --account work", "require an explicit --tenant"),
                ("az rg list --tenant work", "require an explicit --account"),
                (
                    "az devops work-item show 123 --org example --project Example --account work",
                    "require an explicit --tenant",
                ),
                (
                    "az devops work-item show 123 --org example --project Example --tenant work",
                    "require an explicit --account",
                ),
                (
                    "az rg browse --account work --tenant work",
                    "not registered for the shell",
                ),
                ("az role assignment create", "not registered for the shell"),
            ] {
                let result = match command.parse::<CloudTerrastodonShellExpression>() {
                    Ok(expression) => expression.prepare(&executor).await,
                    Err(error) => Err(error),
                };
                let Err(error) = result else {
                    panic!("agent pipeline accepted {command}");
                };
                assert!(format!("{error:#}").contains(reason));
            }
            let tenant_default: CloudTerrastodonShellExpression =
                "az tenant show-default".parse()?;
            assert!(
                tenant_default
                    .review_read_only()?
                    .iter()
                    .all(|stage| stage.subspace_snapshot().is_read_only()),
                "az tenant show-default should be registered as a read-only shell operation"
            );
            let devops_only = ShellRuleEngine::new(vec![ShellRuleEntry {
                id: ShellRuleExpression::BUILT_IN_AZURE_DEVOPS_EXPLICIT_IDENTITY_ID.parse()?,
                expression: ShellRuleExpression::BUILT_IN_AZURE_DEVOPS_EXPLICIT_IDENTITY_EXPRESSION
                    .parse()?,
            }]);
            let executor = executor.with_authorization_policy(Arc::new(devops_only));
            // An explicit disabled source exercises argument admission without
            // reading the machine's default account or acquiring credentials.
            for (command, reason) in [
                ("az rg list --auth-source none", "authentication is disabled"),
                (
                    "az devops work-item show 123 --org example --project Example --auth-source none",
                    "require an explicit --account",
                ),
            ] {
                let expression: CloudTerrastodonShellExpression = command.parse()?;
                let Err(error) = expression.prepare(&executor).await else {
                    panic!("agent pipeline accepted {command}");
                };
                assert!(format!("{error:#}").contains(reason), "{error:#}");
            }
            Ok(())
        })
        .await
}

#[tokio::test]
async fn notebook_iteration_binds_values_and_rejects_nested_writes() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            );
            let mut variables = ShellVariables::default();
            let name = variables.store(CliOutput::facet(vec!["1".to_owned(), "2".to_owned()]));
            let expression: CloudTerrastodonShellExpression =
                format!("var show {name} | for-each 'echo sample | shape --depth={{}}'").parse()?;
            let output = expression
                .prepare_read_only(&executor, None)
                .await?
                .invoke_with_variables(&executor, &variables)
                .await?;
            assert_eq!(
                output
                    .peek_facet()
                    .unwrap()
                    .into_list_like()?
                    .iter()
                    .count(),
                2
            );

            let commands = variables.store(CliOutput::facet(vec!["echo".to_owned(), "time".to_owned()]));
            let expression: CloudTerrastodonShellExpression = format!(
                "var show {commands} | for-each --keep-errors 'agent rule add --command={{}} --action deny'"
            ).parse()?;
            let output = expression
                .prepare_read_only(&executor, None)
                .await?
                .invoke_with_variables(&executor, &variables)
                .await?;
            let report = output
                .render(Some(OutputFormat::Json), false, executor.cancellation())?
                .unwrap();
            assert_eq!(
                report
                    .matches("agent rule add is unavailable in read-only mode")
                    .count(),
                2,
                "{report}"
            );
            Ok(())
        })
        .await
}

#[tokio::test]
async fn row_pipelines_project_filter_and_extend_explicit_records() -> Result<()> {
    CancellationToken::new().with_async_scope(async |scope| {
        let executor = CloudTerrastodonExecutor::new(
            WorkCache::temporary()?,
            Arc::new(AnonymousAuthenticationProvider),
            scope,
        );
        let run = async |expression: &str| {
            let output = expression.parse::<CloudTerrastodonShellExpression>()?
                .prepare_read_only(&executor, None).await?.invoke(&executor).await?;
            eyre::Ok(output.render(None, true, executor.cancellation())?.unwrap())
        };
        #[derive(facet::Facet, Debug, PartialEq)]
        struct Row {
            item: u32,
            plus_one: u32,
            somename: String,
            b: u32,
        }
        let json = run("[1, 2, 3] | ? { $_ >= 2 } | select { item: $_, plus_one = $_ + 1 } | extend somename=$_.plus_one as json, b:4 | as json").await?;
        assert_eq!(facet_json::from_str::<Vec<Row>>(&json)?, [
            Row { item: 2, plus_one: 3, somename: "3".to_owned(), b: 4 },
            Row { item: 3, plus_one: 4, somename: "4".to_owned(), b: 4 },
        ]);
        let json = run(r#"["one | echo two"] | project { echo $_ } | as json"#).await?;
        assert_eq!(facet_json::from_str::<Vec<String>>(&json)?, ["one | echo two"]);
        for request in [
            "[1] | map { agent rule add --command=echo --action=deny }",
            "[1] | extend value = agent rule add --command=echo --action=deny",
            "[1] | where { agent rule add --command=echo --action=deny }",
        ] {
            let expression = request.parse::<CloudTerrastodonShellExpression>()?;
            assert!(format!("{:#}", expression.review_read_only().unwrap_err()).contains("unavailable in a read-only row pipeline"));
        }
        let agent = executor.with_origin(ExecutionOrigin::Agent);
        let expression = "[1] | % { echo $_ }".parse::<CloudTerrastodonShellExpression>()?;
        assert!(format!("{:#}", expression.prepare_read_only(&agent, None).await.err().unwrap()).contains("require a human shell session"));
        Ok(())
    }).await
}

#[tokio::test]
async fn collection_aliases_default_to_one_and_preserve_row_order() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            );
            for (expression, expected) in [
                ("[3, 1, 2] | first", &[3][..]),
                ("[3, 1, 2] | top", &[3][..]),
                ("[3, 1, 2] | last", &[2][..]),
                ("[3, 1, 2] | last 2", &[1, 2][..]),
                ("[3, 1, 2] | reverse", &[2, 1, 3][..]),
                ("[3, 1, 2] | rev | take 2", &[2, 1][..]),
                ("[3, 1, 2] | rev | last 2", &[1, 3][..]),
                ("[3, 1, 3, 2, 1] | unique", &[3, 1, 2][..]),
                (
                    r#"[{"id":3},{"id":1},{"id":3}] | distinct | get id"#,
                    &[3, 1][..],
                ),
                (
                    r#"[{"id":3},{"id":1},{"id":2}] | get id | last 2"#,
                    &[1, 2][..],
                ),
            ] {
                let output = expression
                    .parse::<CloudTerrastodonShellExpression>()?
                    .prepare_read_only(&executor, None)
                    .await?
                    .invoke(&executor)
                    .await?;
                let json = output
                    .render(Some(OutputFormat::Json), false, executor.cancellation())?
                    .unwrap();
                assert_eq!(
                    facet_json::from_str::<Vec<i32>>(&json)?,
                    expected,
                    "{expression}"
                );
            }
            for (expression, expected) in [
                ("[3, 1, 3] | count", 3),
                ("[3, 1, 3] | distinct | count", 2),
                ("[] | count", 0),
            ] {
                let output = expression
                    .parse::<CloudTerrastodonShellExpression>()?
                    .prepare_read_only(&executor, None)
                    .await?
                    .invoke(&executor)
                    .await?;
                let json = output
                    .render(Some(OutputFormat::Json), false, executor.cancellation())?
                    .unwrap();
                assert_eq!(
                    facet_json::from_str::<usize>(&json)?,
                    expected,
                    "{expression}"
                );
            }
            Ok(())
        })
        .await
}

#[tokio::test]
async fn identity_lists_prepare_without_authentication_and_require_command_approval() -> Result<()>
{
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            )
            .with_origin(ExecutionOrigin::Agent);
            let mut policy = AgentApprovalPolicy::default();
            for (input, expected) in [
                ("account list", "account list"),
                ("az tenant list", "azure tenant list"),
            ] {
                let expression: CloudTerrastodonShellExpression = input.parse()?;
                let prepared = expression.prepare(&executor).await?;
                let [stage] = prepared.stages() else {
                    panic!("expected one command for {input}");
                };
                assert_eq!(stage.command, expected);
                assert!(!prepared.needs_work_cache());
                assert_eq!(
                    prepared.approval_evaluations(&policy)?[0]
                        .evaluation
                        .effective_rule,
                    AgentApprovalRule::Ask
                );
                policy.set(
                    &AgentApprovalTarget::Command(stage.command.clone()),
                    AgentApprovalRule::Allow,
                );
                assert_eq!(
                    prepared.approval_evaluations(&policy)?[0]
                        .evaluation
                        .effective_rule,
                    AgentApprovalRule::Allow
                );
            }
            let pipeline = "account list | limit 5".parse::<CloudTerrastodonShellExpression>()?;
            let prepared = pipeline.prepare(&executor).await?;
            let [account, limit] = prepared.stages() else {
                panic!("expected a two-stage pipeline");
            };
            assert_eq!(account.invocation, "account list");
            assert_eq!(limit.invocation, "limit 5");
            assert_eq!(account.notes.len(), 1);
            assert!(
                "account logout all"
                    .parse::<CloudTerrastodonShellExpression>()
                    .is_err()
            );
            Ok(())
        })
        .await
}

#[tokio::test]
async fn a_permit_saved_in_chat_applies_to_the_next_tool_call() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            );
            let store = AgentApprovalStore::new(executor.cache()?.root().join("agent-chat"));
            let rules = store.set(&"echo".parse()?, AgentApprovalRule::Ask)?;
            let (events, mut received) = mpsc::unbounded_channel();
            let handler = AgentChatToolHandler {
                rule_refinement: None,
                thread_id: None,
                result_budget: AgentToolResultBudget::new(None, rules.settings),
                rules,
                rule_store: store.clone(),
                decision_log: OperationAuthorizationDecisionLog::in_memory(),
                scope_context: OperationAuthorizationScopeContext::default()
                    .with_thread_id("test-thread")
                    .with_fresh_turn_id(),
                supports_tools: true,
                work_cache: GuiWorkCache::CallerOwned,
                live_authentication: None,
                tool_results: Default::default(),
                events,
                ctx: Context::default(),
            };
            let call = shell_call("echo hello")?;
            let echo_operation = AgentShellCommand::resolve("echo")?.canonical_operation_name();
            let rule = ShellRuleExpression::for_operation_decision(
                &echo_operation,
                None,
                AgentApprovalRule::Allow,
            )?;
            let (output, ()) = timeout(Duration::from_secs(5), async {
                tokio::join!(handler.invoke(&call, &executor), async {
                    assert!(matches!(
                        received.recv().await,
                        Some(AgentChatTurnEvent::ToolCommand { .. })
                    ));
                    let Some(AgentChatTurnEvent::PipelineReview(mut review)) =
                        received.recv().await
                    else {
                        panic!("expected an inline review");
                    };
                    assert!(
                        review
                            .take_actions()
                            .unwrap()
                            .send(AgentChatPipelineReviewAction::Decide(
                                AgentChatReviewDecision::Approve(
                                    AgentChatPipelineApproval::permissions_only(vec![(
                                        0,
                                        AgentChatPipelinePermission::SaveRule(rule.clone()),
                                    )]),
                                ),
                            ))
                            .is_ok()
                    );
                    assert!(matches!(
                        received.recv().await,
                        Some(AgentChatTurnEvent::PipelineRulesSaved)
                    ));
                })
            })
            .await?;
            assert_eq!(facet_json::from_str::<String>(&output?)?, "hello");
            assert!(matches!(
                received.try_recv()?,
                AgentChatTurnEvent::ToolResult(_)
            ));
            assert!(
                store
                    .load()?
                    .shell_rules()
                    .iter()
                    .any(|entry| entry.expression == rule)
            );
            let output =
                timeout(Duration::from_secs(5), handler.invoke(&call, &executor)).await??;
            assert_eq!(facet_json::from_str::<String>(&output)?, "hello");
            assert!(matches!(
                received.try_recv()?,
                AgentChatTurnEvent::ToolCommand { .. }
            ));
            let AgentChatTurnEvent::PipelineReview(review) = received.try_recv()? else {
                panic!("expected automatic evaluation in the transcript");
            };
            assert!(!review.is_pending());
            assert!(matches!(
                received.try_recv()?,
                AgentChatTurnEvent::ToolResult(_)
            ));
            assert!(matches!(received.try_recv(), Err(TryRecvError::Empty)));
            Ok(())
        })
        .await
}

#[tokio::test]
async fn retry_reevaluates_a_waiting_pipeline_with_saved_rules() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            );
            for action in [AgentApprovalRule::Allow, AgentApprovalRule::Deny] {
                let store = AgentApprovalStore::new(executor.cache()?.root().join(action.label()));
                let rules = store.set(&"echo".parse()?, AgentApprovalRule::Ask)?;
                let echo_operation = AgentShellCommand::resolve("echo")?.canonical_operation_name();
                let rule =
                    ShellRuleExpression::for_operation_decision(&echo_operation, None, action)?;
                let (events, mut received) = mpsc::unbounded_channel();
                let handler = AgentChatToolHandler {
                    rule_refinement: None,
                    thread_id: None,
                    result_budget: AgentToolResultBudget::new(None, rules.settings),
                    rules,
                    rule_store: store.clone(),
                    decision_log: OperationAuthorizationDecisionLog::in_memory(),
                    scope_context: OperationAuthorizationScopeContext::default()
                        .with_thread_id("test-thread")
                        .with_fresh_turn_id(),
                    supports_tools: true,
                    work_cache: GuiWorkCache::CallerOwned,
                live_authentication: None,
                    tool_results: Default::default(),
                    events,
                    ctx: Context::default(),
                };
                let call = shell_call("echo hello")?;
                let (output, ()) = timeout(Duration::from_secs(5), async {
                    tokio::join!(handler.invoke(&call, &executor), async {
                        assert!(matches!(
                            received.recv().await,
                            Some(AgentChatTurnEvent::ToolCommand { .. })
                        ));
                        let Some(AgentChatTurnEvent::PipelineReview(mut review)) =
                            received.recv().await
                        else {
                            panic!("expected a waiting pipeline review");
                        };
                        assert!(review.is_pending());
                        store.enable_shell_rules(vec![rule]).unwrap();
                        review.retry();
                        let Some(AgentChatTurnEvent::PipelineReviewRefreshed(stages)) =
                            received.recv().await
                        else {
                            panic!("expected refreshed pipeline rules");
                        };
                        assert_eq!(stages[0].evaluation.effective_rule, action);
                        review.apply_refreshed_rules(stages);
                        assert!(!review.is_pending());
                    })
                })
                .await?;
                let output = output?;
                if action == AgentApprovalRule::Allow {
                    assert_eq!(facet_json::from_str::<String>(&output)?, "hello");
                    assert!(matches!(
                        received.try_recv()?,
                        AgentChatTurnEvent::ToolResult(_)
                    ));
                } else {
                    assert_eq!(output, "Parsed pipeline denied");
                    assert!(matches!(
                        received.try_recv()?,
                        AgentChatTurnEvent::Tool { .. }
                    ));
                }
            }
            Ok(())
        })
        .await
}

#[tokio::test]
async fn refinement_allows_speculation_and_requires_approval_to_save_a_scoped_rule() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            );
            let store = AgentApprovalStore::new(executor.cache()?.root().join("agent-chat"));
            let rules = store.set(&"agent rule add".parse()?, AgentApprovalRule::Allow)?;
            let (events, mut received) = mpsc::unbounded_channel();
            let mut handler = AgentChatToolHandler {
                result_budget: AgentToolResultBudget::new(None, rules.settings),
                rules,
                rule_store: store.clone(),
                decision_log: OperationAuthorizationDecisionLog::in_memory(),
                scope_context: OperationAuthorizationScopeContext::default()
                    .with_thread_id("test-thread")
                    .with_fresh_turn_id(),
                rule_refinement: None,
                thread_id: None,
                supports_tools: true,
                work_cache: GuiWorkCache::CallerOwned,
                live_authentication: None,
                tool_results: Default::default(),
                events,
                ctx: Context::default(),
            };
            let test = shell_call("agent rule test -- 'echo hello'")?;
            let rejected =
                timeout(Duration::from_secs(5), handler.invoke(&test, &executor)).await??;
            assert!(rejected.contains("available in permission refinement chats"));
            assert!(matches!(
                received.try_recv()?,
                AgentChatTurnEvent::ToolCommand { .. }
            ));
            assert!(matches!(
                received.try_recv()?,
                AgentChatTurnEvent::Tool { .. }
            ));

            handler.rule_refinement = Some("echo".to_owned());
            let evaluated =
                timeout(Duration::from_secs(5), handler.invoke(&test, &executor)).await??;
            assert!(evaluated.contains("echo hello"));
            assert!(matches!(
                received.try_recv()?,
                AgentChatTurnEvent::ToolCommand { .. }
            ));
            let AgentChatTurnEvent::PipelineReview(review) = received.try_recv()? else {
                panic!("expected speculative evaluation in history");
            };
            assert!(!review.is_pending());
            assert!(matches!(
                received.try_recv()?,
                AgentChatTurnEvent::ToolResult(_)
            ));
            assert!(
                store
                    .load()?
                    .shell_rules()
                    .iter()
                    .all(|rule| rule.id.as_str().starts_with("built-in:"))
            );

            let unrelated = shell_call("agent rule add --command time --action permit")?;
            let rejected = timeout(
                Duration::from_secs(5),
                handler.invoke(&unrelated, &executor),
            )
            .await??;
            assert!(rejected.contains("can change rules for \"echo\""));
            assert!(matches!(
                received.try_recv()?,
                AgentChatTurnEvent::ToolCommand { .. }
            ));
            assert!(matches!(
                received.try_recv()?,
                AgentChatTurnEvent::Tool { .. }
            ));

            let add =
                shell_call("agent rule add --command echo --exact-arguments hello --action deny")?;
            let (saved, ()) = timeout(Duration::from_secs(5), async {
                tokio::join!(handler.invoke(&add, &executor), async {
                    assert!(matches!(
                        received.recv().await,
                        Some(AgentChatTurnEvent::ToolCommand { .. })
                    ));
                    let Some(AgentChatTurnEvent::PipelineReview(mut review)) =
                        received.recv().await
                    else {
                        panic!("expected a fresh approval before writing rules");
                    };
                    assert!(
                        store
                            .load()
                            .unwrap()
                            .shell_rules()
                            .iter()
                            .all(|rule| rule.id.as_str().starts_with("built-in:"))
                    );
                    assert!(
                        review
                            .take_actions()
                            .unwrap()
                            .send(AgentChatPipelineReviewAction::Decide(
                                AgentChatReviewDecision::Approve(
                                    AgentChatPipelineApproval::permissions_only(Vec::new()),
                                ),
                            ))
                            .is_ok()
                    );
                })
            })
            .await?;
            let proposal: AgentRuleRecord = facet_json::from_str(&saved?)?;
            let AgentRuleDefinition::Shell { expression, .. } = &proposal.current.definition else {
                panic!("expected a shell rule proposal");
            };
            assert!(expression.as_str().contains("hello"));
            assert!(expression.as_str().contains("deny"));
            assert_eq!(
                proposal.current.state,
                AgentRuleState::DisabledAwaitingReview
            );
            let policy = store.load()?;
            assert!(
                policy
                    .shell_rules()
                    .iter()
                    .all(|rule| rule.id.as_str().starts_with("built-in:"))
            );
            assert!(policy.rule_records().contains(&proposal));
            assert!(matches!(
                received.try_recv()?,
                AgentChatTurnEvent::PipelineRulesSaved
            ));
            assert!(matches!(
                received.try_recv()?,
                AgentChatTurnEvent::ToolResult(_)
            ));
            Ok(())
        })
        .await
}

#[tokio::test]
async fn thread_scoped_permit_applies_within_budget_and_stops_after_revocation() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            );
            let store = AgentApprovalStore::new(executor.cache()?.root().join("agent-chat"));
            let rules = store.set(&"echo".parse()?, AgentApprovalRule::Ask)?;
            let decision_log = OperationAuthorizationDecisionLog::in_memory();
            let scope_context = OperationAuthorizationScopeContext::default()
                .with_thread_id("thread-budget")
                .with_fresh_turn_id();
            let (events, mut received) = mpsc::unbounded_channel();
            let handler = AgentChatToolHandler {
                rule_refinement: None,
                thread_id: None,
                result_budget: AgentToolResultBudget::new(None, rules.settings),
                rules,
                rule_store: store.clone(),
                decision_log: decision_log.clone(),
                scope_context,
                supports_tools: true,
                work_cache: GuiWorkCache::CallerOwned,
                live_authentication: None,
                tool_results: Default::default(),
                events,
                ctx: Context::default(),
            };

            let stage = "echo hello"
                .parse::<CloudTerrastodonShellExpression>()?
                .review_read_only()?
                .remove(0);
            let permit = OperationAuthorizationPermitDetails {
                permit_id: OperationAuthorizationPermitDetails::new_permit_id(),
                operation: stage.operation_name.clone(),
                granted_at: jiff::Timestamp::now(),
                grant_timespan: None,
                execution_timeout: None,
                max_uses: Some(2),
                scope: OperationAuthorizationScope::Thread("thread-budget".to_owned()),
                argument_match: OperationAuthorizationArgumentMatch::StructurallyEquivalent(
                    stage.canonical_arguments.clone().unwrap(),
                ),
                approved_subspace_snapshot: stage.subspace_snapshot(),
                rule_id: None,
                note: Some("Allow twice in this thread".to_owned()),
            };
            let permit_id = permit.permit_id;
            let call = shell_call("echo hello")?;

            // First call prompts; user grants a 2-use thread permit.
            let (first_output, ()) = timeout(Duration::from_secs(5), async {
                tokio::join!(handler.invoke(&call, &executor), async {
                    assert!(matches!(
                        received.recv().await,
                        Some(AgentChatTurnEvent::ToolCommand { .. })
                    ));
                    let Some(AgentChatTurnEvent::PipelineReview(mut review)) =
                        received.recv().await
                    else {
                        panic!("expected inline review");
                    };
                    assert!(
                        review
                            .take_actions()
                            .unwrap()
                            .send(AgentChatPipelineReviewAction::Decide(
                                AgentChatReviewDecision::Approve(
                                    AgentChatPipelineApproval::permissions_only(vec![(
                                        0,
                                        AgentChatPipelinePermission::RecordPermit(Box::new(permit)),
                                    )]),
                                ),
                            ))
                            .is_ok()
                    );
                    assert!(matches!(
                        received.recv().await,
                        Some(AgentChatTurnEvent::PipelinePermitsRecorded)
                    ));
                })
            })
            .await?;
            assert_eq!(facet_json::from_str::<String>(&first_output?)?, "hello");
            assert!(matches!(
                received.try_recv()?,
                AgentChatTurnEvent::ToolResult(_)
            ));

            // Second call runs automatically under the recorded thread permit.
            let second_output =
                timeout(Duration::from_secs(5), handler.invoke(&call, &executor)).await??;
            assert_eq!(facet_json::from_str::<String>(&second_output)?, "hello");
            assert!(matches!(
                received.try_recv()?,
                AgentChatTurnEvent::ToolCommand { .. }
            ));
            let AgentChatTurnEvent::PipelineReview(auto_review) = received.try_recv()? else {
                panic!("expected non-pending review under thread permit");
            };
            assert!(!auto_review.is_pending());
            assert!(matches!(
                received.try_recv()?,
                AgentChatTurnEvent::ToolResult(_)
            ));

            // Revoking the permit forces review again on the next call.
            decision_log.revoke_permit(permit_id, jiff::Timestamp::now(), None)?;
            let (third_output, ()) = timeout(Duration::from_secs(5), async {
                tokio::join!(handler.invoke(&call, &executor), async {
                    assert!(matches!(
                        received.recv().await,
                        Some(AgentChatTurnEvent::ToolCommand { .. })
                    ));
                    let Some(AgentChatTurnEvent::PipelineReview(mut review)) =
                        received.recv().await
                    else {
                        panic!("expected fresh review after permit revocation");
                    };
                    assert!(review.is_pending());
                    assert!(
                        review
                            .take_actions()
                            .unwrap()
                            .send(AgentChatPipelineReviewAction::Decide(
                                AgentChatReviewDecision::deny_and_continue(None)
                            ))
                            .is_ok()
                    );
                    expect_tool_event(&mut received, "Parsed pipeline denied").await;
                })
            })
            .await?;
            assert_eq!(third_output?, "Parsed pipeline denied");
            Ok(())
        })
        .await
}

#[tokio::test]
async fn pipeline_approval_output_sharing_override_works_without_overriding_hard_deny()
-> Result<()> {
    let cancellation = CancellationToken::new();
    cancellation
        .with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            );
            // 1. Default ToolResult is Allow, but user chooses ReviewBeforeSharing on approval.
            {
                let (events, mut received) = mpsc::unbounded_channel();
                let mut rules = AgentApprovalPolicy::default();
                rules.set(&AgentApprovalTarget::ToolResult, AgentApprovalRule::Allow);
                let store = AgentApprovalStore::new(executor.cache()?.root().join("override-ask"));
                store.enable_shell_rules(vec![])?;
                let mut ask_rules = rules.clone();
                ask_rules.settings.force_approval = false;
                let handler = AgentChatToolHandler {
                    rule_refinement: None,
                    thread_id: None,
                    rule_store: store,
                    decision_log: OperationAuthorizationDecisionLog::in_memory(),
                    scope_context: OperationAuthorizationScopeContext::default()
                        .with_thread_id("thread-1")
                        .with_fresh_turn_id(),
                    result_budget: AgentToolResultBudget::new(None, ask_rules.settings),
                    rules: ask_rules,
                    supports_tools: true,
                    work_cache: GuiWorkCache::CallerOwned,
                live_authentication: None,
                    tool_results: Default::default(),
                    events,
                    ctx: Context::default(),
                };
                // Force an Ask stage by using `account list` (which asks by default).
                let ask_call = shell_call("account list")?;
                let (result, ()) = timeout(Duration::from_secs(5), async {
                    tokio::join!(handler.invoke(&ask_call, &executor), async {
                        assert!(matches!(
                            received.recv().await,
                            Some(AgentChatTurnEvent::ToolCommand { .. })
                        ));
                        let Some(AgentChatTurnEvent::PipelineReview(mut review)) =
                            received.recv().await
                        else {
                            panic!("expected pending pipeline review");
                        };
                        assert!(
                            review
                                .take_actions()
                                .unwrap()
                                .send(AgentChatPipelineReviewAction::Decide(
                                    AgentChatReviewDecision::Approve(AgentChatPipelineApproval {
                                        permissions: Vec::new(),
                                        deferred_stages: Vec::new(),
                                        output_sharing: Some(
                                            AgentChatOutputSharingChoice::ReviewBeforeSharing,
                                        ),
                                    }),
                                ))
                                .is_ok()
                        );
                        let Some(AgentChatTurnEvent::ToolResult(entry)) = received.recv().await
                        else {
                            panic!("expected AwaitingApproval tool result");
                        };
                        assert_eq!(entry.status, AgentChatToolResultStatus::AwaitingApproval);
                        let Some(AgentChatTurnEvent::Review(result_review)) =
                            received.recv().await
                        else {
                            panic!("expected output disclosure review prompt");
                        };
                        assert_eq!(result_review.title, "Share tool result with the model");
                        assert!(
                            result_review
                                .answer
                                .send(AgentChatReviewDecision::deny_and_continue(None).into())
                                .is_ok()
                        );
                    })
                })
                .await?;
                assert!(result?.contains("kept tool result #0 private"));
            }

            // 2. Configured ToolResult is Ask, and user chooses ShareAutomatically on approval.
            {
                let (events, mut received) = mpsc::unbounded_channel();
                let mut rules = AgentApprovalPolicy::default();
                rules.set(&AgentApprovalTarget::ToolResult, AgentApprovalRule::Ask);
                let handler = AgentChatToolHandler {
                    rule_refinement: None,
                    thread_id: None,
                    rule_store: AgentApprovalStore::new(
                        executor.cache()?.root().join("override-allow"),
                    ),
                    decision_log: OperationAuthorizationDecisionLog::in_memory(),
                    scope_context: OperationAuthorizationScopeContext::default()
                        .with_thread_id("thread-2")
                        .with_fresh_turn_id(),
                    result_budget: AgentToolResultBudget::new(None, rules.settings),
                    rules,
                    supports_tools: true,
                    work_cache: GuiWorkCache::CallerOwned,
                live_authentication: None,
                    tool_results: Default::default(),
                    events,
                    ctx: Context::default(),
                };
                let ask_call = shell_call("account list")?;
                let (result, ()) = timeout(Duration::from_secs(5), async {
                    tokio::join!(handler.invoke(&ask_call, &executor), async {
                        assert!(matches!(
                            received.recv().await,
                            Some(AgentChatTurnEvent::ToolCommand { .. })
                        ));
                        let Some(AgentChatTurnEvent::PipelineReview(mut review)) =
                            received.recv().await
                        else {
                            panic!("expected pending pipeline review");
                        };
                        assert!(
                            review
                                .take_actions()
                                .unwrap()
                                .send(AgentChatPipelineReviewAction::Decide(
                                    AgentChatReviewDecision::Approve(AgentChatPipelineApproval {
                                        permissions: Vec::new(),
                                        deferred_stages: Vec::new(),
                                        output_sharing: Some(
                                            AgentChatOutputSharingChoice::ShareAutomatically,
                                        ),
                                    }),
                                ))
                                .is_ok()
                        );
                        let Some(AgentChatTurnEvent::ToolResult(entry)) = received.recv().await
                        else {
                            panic!("expected auto-shared tool result");
                        };
                        assert_eq!(entry.status, AgentChatToolResultStatus::Shared);
                    })
                })
                .await?;
                assert!(!result?.contains("kept tool result"));
            }

            // 3. Configured ToolResult is Deny: ShareAutomatically cannot override hard Deny.
            {
                let (events, mut received) = mpsc::unbounded_channel();
                let mut rules = AgentApprovalPolicy::default();
                rules.set(&AgentApprovalTarget::ToolResult, AgentApprovalRule::Deny);
                let handler = AgentChatToolHandler {
                    rule_refinement: None,
                    thread_id: None,
                    rule_store: AgentApprovalStore::new(
                        executor.cache()?.root().join("override-deny"),
                    ),
                    decision_log: OperationAuthorizationDecisionLog::in_memory(),
                    scope_context: OperationAuthorizationScopeContext::default()
                        .with_thread_id("thread-3")
                        .with_fresh_turn_id(),
                    result_budget: AgentToolResultBudget::new(None, rules.settings),
                    rules,
                    supports_tools: true,
                    work_cache: GuiWorkCache::CallerOwned,
                live_authentication: None,
                    tool_results: Default::default(),
                    events,
                    ctx: Context::default(),
                };
                let ask_call = shell_call("account list")?;
                let (result, ()) = timeout(Duration::from_secs(5), async {
                    tokio::join!(handler.invoke(&ask_call, &executor), async {
                        assert!(matches!(
                            received.recv().await,
                            Some(AgentChatTurnEvent::ToolCommand { .. })
                        ));
                        let Some(AgentChatTurnEvent::PipelineReview(mut review)) =
                            received.recv().await
                        else {
                            panic!("expected pending pipeline review");
                        };
                        assert!(
                            review
                                .take_actions()
                                .unwrap()
                                .send(AgentChatPipelineReviewAction::Decide(
                                    AgentChatReviewDecision::Approve(AgentChatPipelineApproval {
                                        permissions: Vec::new(),
                                        deferred_stages: Vec::new(),
                                        output_sharing: Some(
                                            AgentChatOutputSharingChoice::ShareAutomatically,
                                        ),
                                    }),
                                ))
                                .is_ok()
                        );
                        let Some(AgentChatTurnEvent::ToolResult(entry)) = received.recv().await
                        else {
                            panic!("expected withheld tool result");
                        };
                        assert_eq!(entry.status, AgentChatToolResultStatus::Withheld);
                    })
                })
                .await?;
                assert!(result?.contains("kept tool result #0 private"));
            }
            Ok(())
        })
        .await
}

#[tokio::test]
async fn deferred_permit_decision_pauses_after_results_and_covers_subsequent_calls() -> Result<()> {
    use cloud_terrastodon_execution::OperationAuthorizationArgumentMatch;
    use cloud_terrastodon_execution::OperationAuthorizationPermitDetails;
    use cloud_terrastodon_execution::OperationAuthorizationScope;
    use jiff::Timestamp;
    use jiff::ToSpan;

    let cancellation = CancellationToken::new();
    cancellation
        .with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            );
            let (events, mut received) = mpsc::unbounded_channel();
            let mut rules = AgentApprovalPolicy::default();
            rules.set(&AgentApprovalTarget::ToolResult, AgentApprovalRule::Allow);
            let handler = AgentChatToolHandler {
                rule_refinement: None,
                thread_id: None,
                rule_store: AgentApprovalStore::new(
                    executor.cache()?.root().join("deferred-permit"),
                ),
                decision_log: OperationAuthorizationDecisionLog::in_memory(),
                scope_context: OperationAuthorizationScopeContext::default()
                    .with_thread_id("thread-deferred")
                    .with_fresh_turn_id(),
                result_budget: AgentToolResultBudget::new(Some(128_000), rules.settings),
                rules,
                supports_tools: true,
                work_cache: GuiWorkCache::CallerOwned,
                live_authentication: None,
                tool_results: Default::default(),
                events,
                ctx: Context::default(),
            };
            let ask_call = shell_call("account list | select id | limit 1")?;

            // First call: user chooses "Permit once, decide after results".
            let (first_result, ()) = timeout(Duration::from_secs(5), async {
                tokio::join!(handler.invoke(&ask_call, &executor), async {
                    assert!(matches!(
                        received.recv().await,
                        Some(AgentChatTurnEvent::ToolCommand { .. })
                    ));
                    let Some(AgentChatTurnEvent::PipelineReview(mut review)) =
                        received.recv().await
                    else {
                        panic!("expected pending pipeline review");
                    };
                    assert!(
                        review
                            .take_actions()
                            .unwrap()
                            .send(AgentChatPipelineReviewAction::Decide(
                                AgentChatReviewDecision::Approve(AgentChatPipelineApproval {
                                    permissions: Vec::new(),
                                    deferred_stages: vec![0],
                                    output_sharing: Some(
                                        AgentChatOutputSharingChoice::ShareAutomatically,
                                    ),
                                }),
                            ))
                            .is_ok()
                    );
                    let Some(AgentChatTurnEvent::ToolResult(entry)) = received.recv().await else {
                        panic!("expected shared tool result before post-run permit review");
                    };
                    assert_eq!(entry.status, AgentChatToolResultStatus::Shared);
                    let Some(AgentChatTurnEvent::Review(post_run)) = received.recv().await else {
                        panic!("expected post-run deferred permit review");
                    };
                    assert_eq!(post_run.title, "Permit command for future calls");
                    assert_eq!(post_run.tool_result_index, Some(0));
                    assert!(!post_run.awaiting_output_disclosure);
                    assert_eq!(post_run.deferred_stages.len(), 1);
                    let stage = &post_run.deferred_stages[0].stage;
                    let permit = OperationAuthorizationPermitDetails {
                        permit_id: OperationAuthorizationPermitDetails::new_permit_id(),
                        operation: stage.operation_name.clone(),
                        granted_at: Timestamp::now(),
                        grant_timespan: Some(8.hours()),
                        execution_timeout: None,
                        max_uses: None,
                        scope: OperationAuthorizationScope::Thread("thread-deferred".to_owned()),
                        argument_match: OperationAuthorizationArgumentMatch::AnyArguments,
                        approved_subspace_snapshot: stage.subspace_snapshot(),
                        rule_id: None,
                        note: Some("Promoted after seeing results".to_owned()),
                    };
                    assert!(
                        post_run
                            .answer
                            .send(AgentChatReviewReply {
                                decision: AgentChatReviewDecision::Approve(()),
                                promoted_permissions: vec![(
                                    stage.invocation.clone(),
                                    AgentChatPipelinePermission::RecordPermit(Box::new(permit)),
                                )],
                            })
                            .is_ok()
                    );
                    assert!(matches!(
                        received.recv().await,
                        Some(AgentChatTurnEvent::PipelinePermitsRecorded)
                    ));
                    assert!(matches!(
                        received.recv().await,
                        Some(AgentChatTurnEvent::PipelineStagePromoted { .. })
                    ));
                    assert!(matches!(
                        received.recv().await,
                        Some(AgentChatTurnEvent::PipelineDeferredReviewCompleted)
                    ));
                })
            })
            .await?;
            assert!(first_result.is_ok());

            // Second call in the same thread should now run without asking again.
            let (second_result, ()) = timeout(Duration::from_secs(5), async {
                tokio::join!(handler.invoke(&ask_call, &executor), async {
                    assert!(matches!(
                        received.recv().await,
                        Some(AgentChatTurnEvent::ToolCommand { .. })
                    ));
                    let Some(AgentChatTurnEvent::PipelineReview(review)) = received.recv().await
                    else {
                        panic!("expected non-pending pipeline review covered by promoted permit");
                    };
                    assert!(!review.is_pending());
                    let Some(AgentChatTurnEvent::ToolResult(entry)) = received.recv().await else {
                        panic!("expected shared tool result on second call");
                    };
                    assert_eq!(entry.status, AgentChatToolResultStatus::Shared);
                })
            })
            .await?;
            assert!(second_result.is_ok());
            Ok(())
        })
        .await
}

async fn expect_tool_event(events: &mut UnboundedReceiver<AgentChatTurnEvent>, expected: &str) {
    let Some(AgentChatTurnEvent::Tool {
        message,
        model_text,
        estimated_response_tokens,
        duration,
        ..
    }) = events.recv().await
    else {
        panic!("expected tool transcript event {expected:?}");
    };
    assert_eq!(message, expected);
    assert_eq!(model_text.as_deref(), Some(expected));
    assert_eq!(
        estimated_response_tokens,
        Some(estimate_text_tokens(expected))
    );
    assert!(duration.is_some());
}

async fn expect_review(
    events: &mut UnboundedReceiver<AgentChatTurnEvent>,
    title: &str,
    summary: &str,
) -> AgentChatReview {
    let Some(AgentChatTurnEvent::Review(review)) = events.recv().await else {
        panic!("expected review {title:?}");
    };
    assert_eq!(review.title, title);
    assert_eq!(review.summary, summary);
    assert!(matches!(events.try_recv(), Err(TryRecvError::Empty)));
    review
}

#[tokio::test]
async fn tool_handler_refreshes_closed_authentication_provider_when_replacement_arrives()
-> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let cache = WorkCache::temporary()?;
            let store = CloudTerrastodonAccountStore::new(cache.root().join("accounts"))?;
            let initial = Arc::new(CredentialAuthenticationProvider::from_store(store.clone()));
            let (tx, rx) = watch::channel(Arc::clone(&initial));
            let executor = CloudTerrastodonExecutor::new(
                cache,
                Arc::clone(&initial) as Arc<dyn cloud_terrastodon_execution::AuthenticationProvider>,
                scope.clone(),
            );
            let (events, _received) = mpsc::unbounded_channel();
            let rules = AgentApprovalPolicy::default();
            let handler = AgentChatToolHandler {
                rule_refinement: None,
                thread_id: None,
                rule_store: AgentApprovalStore::new(executor.cache()?.root().join("live-auth")),
                decision_log: OperationAuthorizationDecisionLog::in_memory(),
                scope_context: OperationAuthorizationScopeContext::default(),
                result_budget: AgentToolResultBudget::new(None, rules.settings),
                rules,
                supports_tools: true,
                work_cache: GuiWorkCache::CallerOwned,
                live_authentication: Some(rx),
                tool_results: Default::default(),
                events,
                ctx: Context::default(),
            };

            // Simulate an account operation closing the old provider before the
            // GUI installs its replacement provider on the watch channel.
            initial.close_and_drain(&scope).await?;
            assert!(initial.is_closed());

            let replacement = Arc::new(CredentialAuthenticationProvider::from_store(store));
            let refresh = handler.refresh_authentication(&executor);
            let publish = async {
                tokio::time::sleep(Duration::from_millis(20)).await;
                tx.send_replace(Arc::clone(&replacement));
            };
            let (refreshed, ()) = timeout(Duration::from_secs(5), async {
                tokio::join!(refresh, publish)
            })
            .await?;
            let refreshed = refreshed?;
            assert!(!replacement.is_closed());
            // The refreshed executor now uses the open replacement provider.
            refreshed.admit(&cloud_terrastodon_auth_types::AuthenticationSelection::Anonymous)?;
            Ok(())
        })
        .await
}

#[tokio::test]
async fn multiline_command_rejection_forwards_full_diagnostic_to_model() -> Result<()> {
    let call = shell_call("not-exist")?;
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            );
            let (events, mut received) = mpsc::unbounded_channel();
            let rules = AgentApprovalPolicy::default();
            let handler = AgentChatToolHandler {
                rule_refinement: None,
                thread_id: None,
                rule_store: AgentApprovalStore::new(executor.cache()?.root().join("agent-chat")),
                decision_log: OperationAuthorizationDecisionLog::in_memory(),
                scope_context: OperationAuthorizationScopeContext::default()
                    .with_thread_id("test-thread")
                    .with_fresh_turn_id(),
                result_budget: AgentToolResultBudget::new(None, rules.settings),
                rules,
                supports_tools: true,
                work_cache: GuiWorkCache::CallerOwned,
                live_authentication: None,
                tool_results: Default::default(),
                events,
                ctx: Context::default(),
            };
            let reply = timeout(Duration::from_secs(5), handler.invoke(&call, &executor)).await??;
            assert!(reply.contains("could not parse command-line arguments"));
            assert!(
                reply.contains("unexpected argument: not-exist"),
                "full multi-line parser detail should reach the model: {reply}"
            );
            assert!(!reply.contains('\x1b'));
            assert!(matches!(
                received.try_recv()?,
                AgentChatTurnEvent::ToolCommand { .. }
            ));
            let AgentChatTurnEvent::Tool {
                model_text,
                estimated_response_tokens,
                diagnostic,
                ..
            } = received.try_recv()?
            else {
                panic!("expected tool rejection event");
            };
            assert!(diagnostic.is_some());
            assert_eq!(model_text.as_deref(), Some(reply.as_str()));
            assert_eq!(estimated_response_tokens, Some(estimate_text_tokens(&reply)));
            Ok(())
        })
        .await
}

#[tokio::test]
async fn optional_deny_reasons_reach_model_and_stopped_notice() -> Result<()> {
    let call = shell_call("echo hello")?;
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            );

            // 1. Deny tool call and continue with reason.
            {
                let (events, mut received) = mpsc::unbounded_channel();
                let mut rules = AgentApprovalPolicy::default();
                rules.settings = CommandProfile::always_ask().apply_to_settings(rules.settings);
                let handler = AgentChatToolHandler {
                    rule_refinement: None,
                    thread_id: None,
                    rule_store: AgentApprovalStore::new(executor.cache()?.root().join("deny-tool")),
                    decision_log: OperationAuthorizationDecisionLog::in_memory(),
                    scope_context: OperationAuthorizationScopeContext::default(),
                    result_budget: AgentToolResultBudget::new(None, rules.settings),
                    rules,
                    supports_tools: true,
                    work_cache: GuiWorkCache::CallerOwned,
                    live_authentication: None,
                    tool_results: Default::default(),
                    events,
                    ctx: Context::default(),
                };
                let (reply, ()) = timeout(Duration::from_secs(5), async {
                    tokio::join!(handler.invoke(&call, &executor), async {
                        assert!(matches!(
                            received.recv().await,
                            Some(AgentChatTurnEvent::ToolCommand { .. })
                        ));
                        let Some(AgentChatTurnEvent::Review(review)) = received.recv().await else {
                            panic!("expected tool call review");
                        };
                        assert!(
                            review
                                .answer
                                .send(
                                    AgentChatReviewDecision::deny_and_continue(Some(
                                        "use a narrower query".to_owned()
                                    ))
                                    .into()
                                )
                                .is_ok()
                        );
                    })
                })
                .await?;
                assert_eq!(reply?, "Tool call denied: use a narrower query");
            }

            // 2. Deny output sharing and continue with reason.
            {
                let (events, mut received) = mpsc::unbounded_channel();
                let mut rules = AgentApprovalPolicy::default();
                rules.set(&AgentApprovalTarget::ToolResult, AgentApprovalRule::Ask);
                let handler = AgentChatToolHandler {
                    rule_refinement: None,
                    thread_id: None,
                    rule_store: AgentApprovalStore::new(
                        executor.cache()?.root().join("deny-output"),
                    ),
                    decision_log: OperationAuthorizationDecisionLog::in_memory(),
                    scope_context: OperationAuthorizationScopeContext::default(),
                    result_budget: AgentToolResultBudget::new(None, rules.settings),
                    rules,
                    supports_tools: true,
                    work_cache: GuiWorkCache::CallerOwned,
                    live_authentication: None,
                    tool_results: Default::default(),
                    events,
                    ctx: Context::default(),
                };
                let (reply, ()) = timeout(Duration::from_secs(5), async {
                    tokio::join!(handler.invoke(&call, &executor), async {
                        assert!(matches!(
                            received.recv().await,
                            Some(AgentChatTurnEvent::ToolCommand { .. })
                        ));
                        assert!(matches!(
                            received.recv().await,
                            Some(AgentChatTurnEvent::PipelineReview(_))
                        ));
                        assert!(matches!(
                            received.recv().await,
                            Some(AgentChatTurnEvent::ToolResult(_))
                        ));
                        let Some(AgentChatTurnEvent::Review(review)) = received.recv().await else {
                            panic!("expected output disclosure review");
                        };
                        assert!(
                            review
                                .answer
                                .send(
                                    AgentChatReviewDecision::deny_and_continue(Some(
                                        "contains internal names".to_owned()
                                    ))
                                    .into()
                                )
                                .is_ok()
                        );
                    })
                })
                .await?;
                assert_eq!(
                    reply?,
                    "The command succeeded. The user kept tool result #0 private. Reason: contains internal names"
                );
            }

            // 3. Deny and stop carries the reason on AgentChatReplyStopped.
            {
                let (events, mut received) = mpsc::unbounded_channel();
                let mut rules = AgentApprovalPolicy::default();
                rules.settings = CommandProfile::always_ask().apply_to_settings(rules.settings);
                let handler = AgentChatToolHandler {
                    rule_refinement: None,
                    thread_id: None,
                    rule_store: AgentApprovalStore::new(executor.cache()?.root().join("deny-stop")),
                    decision_log: OperationAuthorizationDecisionLog::in_memory(),
                    scope_context: OperationAuthorizationScopeContext::default(),
                    result_budget: AgentToolResultBudget::new(None, rules.settings),
                    rules,
                    supports_tools: true,
                    work_cache: GuiWorkCache::CallerOwned,
                    live_authentication: None,
                    tool_results: Default::default(),
                    events,
                    ctx: Context::default(),
                };
                let (result, ()) = timeout(Duration::from_secs(5), async {
                    tokio::join!(handler.invoke(&call, &executor), async {
                        assert!(matches!(
                            received.recv().await,
                            Some(AgentChatTurnEvent::ToolCommand { .. })
                        ));
                        let Some(AgentChatTurnEvent::Review(review)) = received.recv().await else {
                            panic!("expected tool call review");
                        };
                        assert!(
                            review
                                .answer
                                .send(
                                    AgentChatReviewDecision::deny_and_stop(Some(
                                        "wrong account selected".to_owned()
                                    ))
                                    .into()
                                )
                                .is_ok()
                        );
                    })
                })
                .await?;
                let error = result.unwrap_err();
                let stopped = error
                    .downcast_ref::<AgentChatReplyStopped>()
                    .expect("expected AgentChatReplyStopped");
                assert_eq!(stopped.reason.as_deref(), Some("wrong account selected"));
                assert!(stopped.to_string().contains("wrong account selected"));
            }

            Ok(())
        })
        .await
}

#[tokio::test]
async fn deferred_permit_review_deny_and_continue_withholds_result_with_reason() -> Result<()> {
    let cancellation = CancellationToken::new();
    cancellation
        .with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            );
            let (events, mut received) = mpsc::unbounded_channel();
            let mut rules = AgentApprovalPolicy::default();
            rules.set(&AgentApprovalTarget::ToolResult, AgentApprovalRule::Allow);
            let initial_budget = rules.settings.max_result_tokens;
            let handler = AgentChatToolHandler {
                rule_refinement: None,
                thread_id: None,
                rule_store: AgentApprovalStore::new(
                    executor.cache()?.root().join("deferred-deny-continue"),
                ),
                decision_log: OperationAuthorizationDecisionLog::in_memory(),
                scope_context: OperationAuthorizationScopeContext::default()
                    .with_thread_id("thread-deferred-deny")
                    .with_fresh_turn_id(),
                result_budget: AgentToolResultBudget::new(Some(128_000), rules.settings),
                rules,
                supports_tools: true,
                work_cache: GuiWorkCache::CallerOwned,
                live_authentication: None,
                tool_results: Default::default(),
                events,
                ctx: Context::default(),
            };
            let ask_call = shell_call("account list | select id | limit 1")?;

            let (reply, ()) = timeout(Duration::from_secs(5), async {
                tokio::join!(handler.invoke(&ask_call, &executor), async {
                    assert!(matches!(
                        received.recv().await,
                        Some(AgentChatTurnEvent::ToolCommand { .. })
                    ));
                    let Some(AgentChatTurnEvent::PipelineReview(mut review)) =
                        received.recv().await
                    else {
                        panic!("expected pending pipeline review");
                    };
                    assert!(
                        review
                            .take_actions()
                            .unwrap()
                            .send(AgentChatPipelineReviewAction::Decide(
                                AgentChatReviewDecision::Approve(AgentChatPipelineApproval {
                                    permissions: Vec::new(),
                                    deferred_stages: vec![0],
                                    output_sharing: Some(
                                        AgentChatOutputSharingChoice::ShareAutomatically,
                                    ),
                                }),
                            ))
                            .is_ok()
                    );
                    assert!(matches!(
                        received.recv().await,
                        Some(AgentChatTurnEvent::ToolResult(_))
                    ));
                    let Some(AgentChatTurnEvent::Review(post_run)) = received.recv().await else {
                        panic!("expected post-run deferred review");
                    };
                    assert!(!post_run.awaiting_output_disclosure);
                    assert!(
                        post_run
                            .answer
                            .send(AgentChatReviewReply::decision_only(
                                AgentChatReviewDecision::deny_and_continue(Some(
                                    "use show instead".to_owned(),
                                ))
                            ))
                            .is_ok()
                    );
                    let Some(AgentChatTurnEvent::ToolResultStatus {
                        index,
                        status,
                        model_text,
                        ..
                    }) = received.recv().await
                    else {
                        panic!("expected ToolResultStatus updating result to Withheld");
                    };
                    assert_eq!(index, 0);
                    assert_eq!(status, AgentChatToolResultStatus::Withheld);
                    assert_eq!(
                        model_text.as_deref(),
                        Some(
                            "The command succeeded. The user kept tool result #0 private. Reason: use show instead"
                        )
                    );
                })
            })
            .await?;
            assert_eq!(
                reply?,
                "The command succeeded. The user kept tool result #0 private. Reason: use show instead"
            );
            assert_eq!(
                handler.result_budget.available_bytes(None),
                initial_budget * 4
            );
            Ok(())
        })
        .await
}

#[tokio::test]
async fn as_text_sends_plain_text_instead_of_json() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            );
            let (events, mut received) = mpsc::unbounded_channel();
            let rules = AgentApprovalPolicy::default();
            let handler = AgentChatToolHandler {
                rule_refinement: None,
                thread_id: None,
                rule_store: AgentApprovalStore::new(executor.cache()?.root().join("agent-chat")),
                decision_log: OperationAuthorizationDecisionLog::in_memory(),
                scope_context: OperationAuthorizationScopeContext::default()
                    .with_thread_id("test-thread")
                    .with_fresh_turn_id(),
                result_budget: AgentToolResultBudget::new(Some(100_000), rules.settings)
                    .with_max_result_tokens(20_000),
                rules,
                supports_tools: true,
                work_cache: GuiWorkCache::CallerOwned,
                live_authentication: None,
                tool_results: Default::default(),
                events,
                ctx: Context::default(),
            };
            let reply = timeout(
                Duration::from_secs(5),
                handler.invoke(&shell_call("help --text | as text")?, &executor),
            )
            .await??;
            let trimmed = reply.trim_start();
            assert!(!trimmed.starts_with('{'));
            assert!(!trimmed.starts_with('"'));
            assert!(!trimmed.starts_with('['));
            assert!(reply.contains('\n'), "expected plain multi-line help text: {reply:?}");
            while received.try_recv().is_ok() {}
            Ok(())
        })
        .await
}

#[tokio::test]
async fn max_tokens_ceiling_asks_then_runs_under_an_any_arguments_permit() -> Result<()> {
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            );
            let store = AgentApprovalStore::new(executor.cache()?.root().join("agent-chat"));
            let mut rules = AgentApprovalPolicy::default();
            rules.settings.max_result_tokens = 100;
            rules.settings.unknown_context_tokens = 100_000;
            let decision_log = OperationAuthorizationDecisionLog::in_memory();
            let (events, mut received) = mpsc::unbounded_channel();
            let handler = AgentChatToolHandler {
                rule_refinement: None,
                thread_id: None,
                rule_store: store,
                decision_log: decision_log.clone(),
                scope_context: OperationAuthorizationScopeContext::default()
                    .with_thread_id("test-thread")
                    .with_fresh_turn_id(),
                result_budget: AgentToolResultBudget::new(Some(100_000), rules.settings),
                rules,
                supports_tools: true,
                work_cache: GuiWorkCache::CallerOwned,
                live_authentication: None,
                tool_results: Default::default(),
                events,
                ctx: Context::default(),
            };

            // Save a result larger than the default share limit.
            let large = "row ".repeat(400);
            let saved = timeout(
                Duration::from_secs(5),
                handler.invoke(&shell_call(&format!("echo '{large}'"))?, &executor),
            )
            .await??;
            assert!(saved.contains("withheld"));
            assert!(handler.tool_results.get(0).is_ok());
            while received.try_recv().is_ok() {}

            let command = "tool-result show 0 | as --max-tokens 50000";
            let call = shell_call(command)?;
            let denied = timeout(Duration::from_secs(5), async {
                tokio::join!(handler.invoke(&call, &executor), async {
                    assert!(matches!(
                        received.recv().await,
                        Some(AgentChatTurnEvent::ToolCommand { .. })
                    ));
                    let Some(AgentChatTurnEvent::PipelineReview(mut review)) =
                        received.recv().await
                    else {
                        panic!("expected the max-tokens ceiling to require review");
                    };
                    assert!(review.is_pending());
                    assert!(
                        review
                            .take_actions()
                            .unwrap()
                            .send(AgentChatPipelineReviewAction::Decide(
                                AgentChatReviewDecision::deny_and_continue(None),
                            ))
                            .is_ok()
                    );
                })
            })
            .await?;
            assert_eq!(denied.0?, "Parsed pipeline denied");
            while received.try_recv().is_ok() {}

            let stage = command
                .parse::<CloudTerrastodonShellExpression>()?
                .review_read_only()?
                .into_iter()
                .find(|stage| stage.command == "as")
                .expect("expected an as stage");
            decision_log.record_decision(OperationAuthorizationDecisionResponse::permit(
                OperationAuthorizationPermitDetails {
                    permit_id: OperationAuthorizationPermitDetails::new_permit_id(),
                    operation: stage.operation_name.clone(),
                    granted_at: jiff::Timestamp::now(),
                    grant_timespan: None,
                    execution_timeout: None,
                    max_uses: None,
                    scope: OperationAuthorizationScope::GlobalForOrigin(ExecutionOrigin::Agent),
                    argument_match: OperationAuthorizationArgumentMatch::AnyArguments,
                    approved_subspace_snapshot: stage.subspace_snapshot(),
                    rule_id: None,
                    note: Some("Allow as --max-tokens in this test".to_owned()),
                },
            ))?;

            let shared = timeout(Duration::from_secs(5), handler.invoke(&call, &executor)).await??;
            assert!(
                shared.len() > 400,
                "expected the permit to share more than the default result limit: {} bytes",
                shared.len()
            );
            assert!(matches!(
                received.try_recv()?,
                AgentChatTurnEvent::ToolCommand { .. }
            ));
            let AgentChatTurnEvent::PipelineReview(review) = received.try_recv()? else {
                panic!("expected automatic pipeline evaluation under the permit");
            };
            assert!(!review.is_pending());
            let AgentChatTurnEvent::ToolResult(entry) = received.try_recv()? else {
                panic!("expected a retained result");
            };
            assert_eq!(entry.status, AgentChatToolResultStatus::Shared);
            assert!(matches!(received.try_recv(), Err(TryRecvError::Empty)));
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
                let mut rules = AgentApprovalPolicy::default();
                rules.settings.max_result_tokens = 10;
                rules.settings.unknown_context_tokens = 10;
                let (events, mut received) = mpsc::unbounded_channel();
                let handler = AgentChatToolHandler {
                    rule_refinement: None,
                    thread_id: None,
                    rule_store: AgentApprovalStore::new(
                        executor.cache()?.root().join("agent-chat"),
                    ),
                    decision_log: OperationAuthorizationDecisionLog::in_memory(),
                    scope_context: OperationAuthorizationScopeContext::default()
                        .with_thread_id("test-thread")
                        .with_fresh_turn_id(),
                    result_budget: AgentToolResultBudget::new(context_window, rules.settings),
                    rules,
                    supports_tools: true,
                    work_cache: GuiWorkCache::CallerOwned,
                    live_authentication: None,
                    tool_results: Default::default(),
                    events,
                    ctx: Context::default(),
                };
                let value = "line ".repeat(800);
                let sent = timeout(
                    Duration::from_secs(5),
                    handler.invoke(&shell_call(&format!("echo '{value}'"))?, &executor),
                )
                .await??;
                assert!(matches!(
                    received.try_recv()?,
                    AgentChatTurnEvent::ToolCommand { .. }
                ));
                assert!(matches!(
                    received.try_recv()?,
                    AgentChatTurnEvent::PipelineReview(_)
                ));
                let AgentChatTurnEvent::ToolResult(entry) = received.try_recv()? else {
                    panic!("expected a retained oversized result");
                };
                let AgentChatToolResultStatus::TooLarge {
                    allowance_tokens,
                    actual_tokens,
                    actual_tokens_capped,
                    runner_headroom_tokens,
                } = entry.status
                else {
                    panic!("expected the result to be withheld as too large");
                };
                assert!(!actual_tokens_capped);
                assert_eq!(allowance_tokens, 10);
                assert!(sent.contains(&format!("≈{actual_tokens}")));
                assert!(sent.contains("10-token sharing allowance"));
                assert!(sent.contains(&format!("headroom is {runner_headroom_tokens}")));
                if fits_headroom {
                    assert!(actual_tokens <= runner_headroom_tokens);
                    assert!(sent.contains("as text"));
                    assert!(sent.contains("as --max-tokens"));
                } else {
                    assert!(actual_tokens > runner_headroom_tokens);
                    assert!(sent.contains("exceeds the remaining runner context headroom"));
                    assert!(!sent.contains("as --max-tokens"));
                }
            }
            Ok(())
        })
        .await
}
