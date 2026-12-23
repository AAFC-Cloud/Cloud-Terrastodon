use crate::AgentShellCommand;
use crate::scope_pop_command::ScopePopCommand;
use crate::scope_push_command::ScopePushCommand;
use crate::shell_variable_access::ShellVariableAccess;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use eyre::eyre;
use facet::Facet;
#[derive(Clone, Facet)]
pub struct ScopeCommand {
    #[facet(figue::subcommand)]
    pub command: ScopeSubcommand,
}
#[derive(Clone, Facet)]
#[repr(u8)]
pub enum ScopeSubcommand {
    /// Start a new local variable frame.
    Push(ScopePushCommand),
    /// Release the local frame and restore outer bindings.
    Pop(ScopePopCommand),
}
impl ScopeCommand {
    pub(crate) fn prepare(&self) -> Result<(&'static AgentShellCommand, String, bool)> {
        let command = match &self.command {
            ScopeSubcommand::Push(a) => AgentShellCommand::for_args(a)?,
            ScopeSubcommand::Pop(a) => AgentShellCommand::for_args(a)?,
        };
        Ok((command, command.name.clone(), false))
    }
    pub(crate) fn invoke(self, access: &mut ShellVariableAccess<'_>) -> Result<CliOutput> {
        let vars = access
            .write()
            .ok_or_else(|| eyre!("scope requires a writable workspace"))?;
        match self.command {
            ScopeSubcommand::Push(_) => {
                vars.push_scope();
            }
            ScopeSubcommand::Pop(_) => vars.pop_scope()?,
        }
        Ok(CliOutput::facet(vars.depth()))
    }
}
cloud_terrastodon_registry::register_thing!(ScopeCommand);
cloud_terrastodon_registry::register_thing!(ScopeSubcommand);
