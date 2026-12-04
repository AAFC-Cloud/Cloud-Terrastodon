use crate::AgentShellCommand;
use crate::shell_variable_access::ShellVariableAccess;
use crate::standalone_shell_variable_set_cli::StandaloneShellVariableSetArgs;
use crate::standalone_shell_variable_show_cli::StandaloneShellVariableShowArgs;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;

/// Read or assign a typed value in the current shell workspace.
#[derive(Facet)]
pub struct StandaloneShellVariableArgs {
    #[facet(figue::subcommand)]
    pub command: StandaloneShellVariableCommand,
}

#[derive(Facet)]
#[repr(u8)]
pub enum StandaloneShellVariableCommand {
    /// Store a value or the preceding pipeline's typed result.
    Set(StandaloneShellVariableSetArgs),
    /// Return a saved variable's typed value.
    Show(StandaloneShellVariableShowArgs),
}

impl StandaloneShellVariableArgs {
    pub(crate) fn assignment_name(&self) -> Option<&str> {
        match &self.command {
            StandaloneShellVariableCommand::Set(args) => Some(args.name.trim()),
            StandaloneShellVariableCommand::Show(_) => None,
        }
    }

    pub(crate) fn prepare(
        &self,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<(&'static AgentShellCommand, String, bool)> {
        match &self.command {
            StandaloneShellVariableCommand::Set(args) => args.prepare(executor),
            StandaloneShellVariableCommand::Show(args) => {
                let command = AgentShellCommand::for_args(args)?;
                Ok((command, command.name.clone(), false))
            }
        }
    }

    pub(crate) fn invoke(
        self,
        input: Option<CliOutput>,
        variables: &mut ShellVariableAccess<'_>,
    ) -> Result<CliOutput> {
        match self.command {
            StandaloneShellVariableCommand::Set(args) => args.invoke(input, variables.write()),
            StandaloneShellVariableCommand::Show(args) => args.invoke(variables.read()),
        }
    }
}
