use crate::cli::Cli;
use crate::cli::CloudTerrastodonCommand;
use crate::cli::agent::AgentCommand;
use crate::cli::agent::AgentRuleCommand;
use eyre::Result;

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
    let AgentCommand::Rule(rule) = agent.command;
    let AgentRuleCommand::Test(args) = rule.command else {
        panic!("expected the rule test command");
    };
    assert_eq!(args.arguments, command);
    Ok(())
}
