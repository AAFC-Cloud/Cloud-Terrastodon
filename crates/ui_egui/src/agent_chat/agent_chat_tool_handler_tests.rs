use super::agent_approval_policy::AgentApprovalPolicy;
use super::agent_approval_rule::AgentApprovalRule;
use super::agent_chat_review::AgentChatReview;
use super::agent_chat_tool_handler::AgentChatToolHandler;
use super::agent_chat_turn_event::AgentChatTurnEvent;
use crate::gui_work_cache::GuiWorkCache;
use cloud_terrastodon_cache::WorkCache;
use cloud_terrastodon_execution::AnonymousAuthenticationProvider;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_ollama::OllamaToolHandler;
use cloud_terrastodon_ollama_types::OllamaToolCall;
use cloud_terrastodon_ollama_types::OllamaToolCallFunction;
use cloud_terrastodon_shell::AgentShellCommand;
use cloud_terrastodon_shell::CloudTerrastodonShellExpression;
use eframe::egui::Context;
use eyre::Result;
use std::sync::Arc;
use std::time::Duration;
use teamy_cancellation::CancellationToken;
use tokio::sync::mpsc;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::sync::mpsc::error::TryRecvError;
use tokio::time::timeout;

#[tokio::test]
async fn echo_requires_separate_tool_and_command_approvals() -> Result<()> {
    const COMMAND: &str = "echo 'approval | test' | echo | echo";
    let call = OllamaToolCall {
        id: None,
        kind: None,
        function: OllamaToolCallFunction {
            index: 0,
            name: AgentChatToolHandler::NAME.parse()?,
            arguments: [(
                "command".to_owned(),
                facet_json::from_str(&facet_json::to_string(COMMAND)?)?,
            )]
            .into_iter()
            .collect(),
        },
    };
    let cancellation = CancellationToken::new();
    timeout(
        Duration::from_secs(5),
        cancellation.with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            );

            for (command_decision, outcome) in [
                (None, "Tool call denied"),
                (Some(false), "Parsed pipeline denied"),
                (Some(true), "Completed echo | echo | echo"),
            ] {
                let (events, mut received) = mpsc::unbounded_channel();
                let handler = AgentChatToolHandler {
                    rules: AgentApprovalPolicy::default(),
                    supports_tools: true,
                    work_cache: GuiWorkCache::CallerOwned,
                    events,
                    ctx: Context::default(),
                };
                let (result, ()) = tokio::join!(handler.invoke(&call, &executor), async {
                    expect_tool_event(
                        &mut received,
                        &format!("Requested shell_execute\n{COMMAND}"),
                    )
                    .await;
                    let review = expect_review(&mut received, "Approve tool call", COMMAND).await;
                    review.answer.send(command_decision.is_some()).unwrap();

                    if let Some(decision) = command_decision {
                        let review = expect_review(
                            &mut received,
                            "Approve parsed pipeline",
                            "echo \"approval | test\" | echo | echo",
                        )
                        .await;
                        review.answer.send(decision).unwrap();
                    }
                    expect_tool_event(&mut received, outcome).await;
                });
                let result = result?;
                if command_decision == Some(true) {
                    let result: String = facet_json::from_str(&result)?;
                    assert_eq!(result, "approval | test");
                } else {
                    assert_eq!(result, outcome);
                }
                assert!(matches!(received.try_recv(), Err(TryRecvError::Empty)));
            }
            Ok(())
        }),
    )
    .await?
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
                    "az rg browse --account work --tenant work",
                    "supports only 'az resource-group list'",
                ),
                ("az tenant list", "supports only 'az resource-group list'"),
            ] {
                let expression: CloudTerrastodonShellExpression = command.parse()?;
                let Err(error) = expression.prepare(&executor).await else {
                    panic!("agent pipeline accepted {command}");
                };
                assert!(format!("{error:#}").contains(reason));
            }
            Ok(())
        })
        .await
}

#[test]
fn pipeline_approval_applies_to_later_commands() {
    let catalogue = AgentShellCommand::catalogue().unwrap();
    let find = |name| {
        catalogue
            .iter()
            .find(|command| command.name == name)
            .unwrap()
    };
    let (echo, time, azure) = (
        find("echo"),
        find("time"),
        find("azure resource-group list"),
    );
    let mut policy = AgentApprovalPolicy::default();
    *policy.command_mut(echo).unwrap() = AgentApprovalRule::Allow;
    *policy.command_mut(time).unwrap() = AgentApprovalRule::Deny;
    assert!(policy.command_mut(azure).is_none());
    assert!(matches!(
        policy.pipeline(&[echo, azure]),
        AgentApprovalRule::Ask
    ));
    assert!(matches!(
        policy.pipeline(&[echo, azure, time]),
        AgentApprovalRule::Deny
    ));
}

async fn expect_tool_event(events: &mut UnboundedReceiver<AgentChatTurnEvent>, expected: &str) {
    let Some(AgentChatTurnEvent::Tool(message)) = events.recv().await else {
        panic!("expected tool transcript event {expected:?}");
    };
    assert_eq!(message, expected);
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
