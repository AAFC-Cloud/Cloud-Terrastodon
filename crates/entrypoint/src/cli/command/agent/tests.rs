use crate::cli::Cli;
use crate::cli::CloudTerrastodonCommand;
use crate::cli::agent::AgentCommand;
use crate::cli::agent::AgentRuleCommand;
use cloud_terrastodon_shell::AGENT_CHAT_SYSTEM_PROMPT_TEMPLATE;
use eyre::Result;
use teamy_cancellation::CancellationToken;

#[test]
fn rule_test_preserves_underlying_command_arguments() -> Result<()> {
    let command = [
        "az",
        "resource-group",
        "list",
        "--account",
        "personal account",
        "--tenant",
        "personal",
        "|",
        "select",
        "name, location",
    ];
    let argv = ["agent", "rule", "test", "--"]
        .into_iter()
        .chain(command)
        .collect::<Vec<_>>();
    let parsed: Cli = figue::from_slice(&argv).into_result()?.get();
    let Some(CloudTerrastodonCommand::Agent(agent)) = parsed.command else {
        panic!("expected the agent command");
    };
    let AgentCommand::Rule(rule) = agent.command else {
        panic!("expected the rule command");
    };
    let AgentRuleCommand::Test(args) = rule.command else {
        panic!("expected the rule test command");
    };
    assert_eq!(args.arguments, command);
    Ok(())
}

#[tokio::test]
async fn prompt_template_command_prints_the_unrendered_prompt() -> Result<()> {
    let parsed: Cli = figue::from_slice(&["agent", "prompt", "template"])
        .into_result()?
        .get();
    let Some(CloudTerrastodonCommand::Agent(agent)) = parsed.command else {
        panic!("expected the agent command");
    };
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let text = agent.invoke(&scope).await?.render(None, false, &scope)?;
            assert_eq!(
                text.as_deref().map(str::trim_end),
                Some(AGENT_CHAT_SYSTEM_PROMPT_TEMPLATE)
            );
            Ok(())
        })
        .await
}
