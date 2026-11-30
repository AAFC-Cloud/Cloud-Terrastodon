use crate::CloudTerrastodonPreparedShellExpression;
use crate::CloudTerrastodonStandaloneShellArgs;
use crate::shell_token::ShellToken;
use crate::shell_token_stream::ShellTokenStream;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Report;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use std::ffi::OsString;
use std::str::FromStr;

/// A nonempty sequence of typed shell commands connected by pipes.
pub struct CloudTerrastodonShellExpression {
    commands: Vec<CloudTerrastodonStandaloneShellArgs>,
}

impl FromStr for CloudTerrastodonShellExpression {
    type Err = Report;

    fn from_str(input: &str) -> Result<Self> {
        let mut commands = Vec::new();
        let mut args = Vec::new();
        for token in ShellTokenStream::new(input) {
            match token? {
                ShellToken::Literal(literal) => args.push(OsString::from(literal)),
                ShellToken::Pipe => {
                    ensure!(!args.is_empty(), "a command is required before '|'");
                    commands.push(Self::parse_command(
                        std::mem::take(&mut args),
                        commands.len() + 1,
                    )?);
                }
            }
        }
        ensure!(!args.is_empty(), "expected a shell command");
        commands.push(Self::parse_command(args, commands.len() + 1)?);
        Ok(Self { commands })
    }
}

impl CloudTerrastodonShellExpression {
    fn parse_command(
        args: Vec<OsString>,
        position: usize,
    ) -> Result<CloudTerrastodonStandaloneShellArgs> {
        let config = figue::builder::<CloudTerrastodonStandaloneShellArgs>()?
            .cli(|cli| cli.args_os(args).strict())
            .build();
        Ok(figue::Driver::new(config)
            .run()
            .into_result()
            .wrap_err_with(|| format!("parsing shell command {position}"))?
            .value)
    }

    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        self.prepare(executor).await?.invoke(executor).await
    }

    /// Validate every command and resolve account selectors before review or execution.
    pub async fn prepare(
        mut self,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<CloudTerrastodonPreparedShellExpression> {
        let mut agent_commands = Vec::with_capacity(self.commands.len());
        let mut summaries = Vec::with_capacity(self.commands.len());
        let mut needs_work_cache = false;
        for command in &mut self.commands {
            let (registered, summary, uses_cache) = command.prepare(executor).await?;
            agent_commands.push(registered);
            summaries.push(summary);
            needs_work_cache |= uses_cache;
        }
        let mut approval_summary = summaries.join(" | ");
        if needs_work_cache {
            approval_summary.push_str(
                "\nAzure list output includes all CLI fields, including tags and properties.",
            );
        }
        Ok(CloudTerrastodonPreparedShellExpression {
            commands: self.commands,
            agent_commands,
            approval_summary,
            needs_work_cache,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CloudTerrastodonStandaloneShellCommand;

    #[test]
    fn rejects_malformed_expressions() {
        for input in [
            "az resource-group list --account work --tenant work --no-cache",
            "echo hello | top 0",
            "echo hello | unknown-command",
            "echo hello || echo goodbye",
            "echo hello |",
            "| echo hello",
            "pwsh -Command whoami",
        ] {
            assert!(
                input.parse::<CloudTerrastodonShellExpression>().is_err(),
                "{input}"
            );
        }
    }

    #[test]
    fn parses_bare_azure_commands_and_rejects_executable_prefixes() -> Result<()> {
        let expression: CloudTerrastodonShellExpression =
            "az resource-group list | top 2".parse()?;
        assert!(matches!(
            expression.commands[0].command,
            CloudTerrastodonStandaloneShellCommand::Azure(_)
        ));
        for input in ["ct az resource-group list", "echo next | ct echo"] {
            assert!(
                input.parse::<CloudTerrastodonShellExpression>().is_err(),
                "{input}"
            );
        }
        Ok(())
    }

    #[test]
    fn treats_each_unquoted_pipe_as_a_command_boundary() -> Result<()> {
        let expression: CloudTerrastodonShellExpression =
            "echo 'one | two' | echo | top 2 | limit 1".parse()?;
        let [first, second, third, fourth] = expression.commands.as_slice() else {
            panic!("expected four commands");
        };
        assert!(
            matches!(&first.command, CloudTerrastodonStandaloneShellCommand::Echo(args) if args.text == ["one | two"])
        );
        assert!(
            matches!(&second.command, CloudTerrastodonStandaloneShellCommand::Echo(args) if args.text.is_empty())
        );
        assert!(
            matches!(&third.command, CloudTerrastodonStandaloneShellCommand::Limit(args) if args.count.get() == 2)
        );
        assert!(
            matches!(&fourth.command, CloudTerrastodonStandaloneShellCommand::Limit(args) if args.count.get() == 1)
        );
        Ok(())
    }

    #[test]
    fn preserves_quotes_across_token_and_command_parsing() -> Result<()> {
        let expression: CloudTerrastodonShellExpression =
            r#"echo left" | "right '' "C:\Program Files\example" "a\"b\\c"|echo"#.parse()?;
        let CloudTerrastodonStandaloneShellCommand::Echo(args) = &expression.commands[0].command
        else {
            panic!("expected an echo command");
        };
        assert_eq!(
            args.text,
            ["left | right", "", r"C:\Program Files\example", "a\"b\\c"]
        );
        assert_eq!(expression.commands.len(), 2);
        assert!(
            "echo 'oops"
                .parse::<CloudTerrastodonShellExpression>()
                .is_err()
        );
        Ok(())
    }

    #[test]
    fn accepts_long_arguments_and_multiline_expressions() -> Result<()> {
        let value = format!("{}\nnext line", "é".repeat(5000));
        let expression: CloudTerrastodonShellExpression =
            format!("echo '{value}'\n|\n echo").parse()?;
        let CloudTerrastodonStandaloneShellCommand::Echo(args) = &expression.commands[0].command
        else {
            panic!("expected an echo command");
        };
        assert_eq!(args.text, [value]);
        assert_eq!(expression.commands.len(), 2);
        Ok(())
    }
}
