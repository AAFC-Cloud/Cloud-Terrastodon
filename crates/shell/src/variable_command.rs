use crate::AgentShellCommand;
use crate::ShellVariables;
use crate::shell_variable_access::ShellVariableAccess;
use crate::variable_set_command::VariableSetCommand;
use crate::variable_show_command::VariableShowCommand;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;

/// Read or assign a typed value in the current shell workspace.
#[derive(Clone, Facet)]
pub struct VariableCommand {
    #[facet(figue::subcommand)]
    pub command: VariableSubcommand,
}

#[derive(Clone, Facet)]
#[repr(u8)]
pub enum VariableSubcommand {
    /// Store a value or the preceding pipeline's typed result.
    Set(VariableSetCommand),
    /// Return a saved variable's typed value.
    Show(VariableShowCommand),
    /// Release a binding, leaving other references alive.
    Unset(crate::variable_unset_command::VariableUnsetCommand),
}

impl VariableCommand {
    pub(crate) fn assignment_name(&self) -> Option<&str> {
        match &self.command {
            VariableSubcommand::Set(args) => Some(args.name.trim()),
            VariableSubcommand::Show(_) | VariableSubcommand::Unset(_) => None,
        }
    }

    pub(crate) fn prepare(
        &self,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<(&'static AgentShellCommand, String, bool)> {
        match &self.command {
            VariableSubcommand::Set(args) => args.prepare(executor),
            VariableSubcommand::Unset(args) => {
                eyre::ensure!(
                    executor.origin() == cloud_terrastodon_execution::ExecutionOrigin::User
                        || (executor.scope_context().thread_id.is_some()
                            && executor.scope_context().tool_call_id.is_some()),
                    "var unset requires a private chat or human workspace"
                );
                ShellVariables::validate_name(&args.name)?;
                let command = AgentShellCommand::for_args(args)?;
                Ok((command, command.name.clone(), false))
            }
            VariableSubcommand::Show(args) => {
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
            VariableSubcommand::Set(args) => args.invoke(input, variables.write()),
            VariableSubcommand::Show(args) => args.invoke(variables.read()),
            VariableSubcommand::Unset(args) => {
                let vars = variables
                    .write()
                    .ok_or_else(|| eyre::eyre!("var unset requires a writable workspace"))?;
                Ok(CliOutput::facet(
                    vars.unset(ShellVariables::validate_name(&args.name)?),
                ))
            }
        }
    }
}
