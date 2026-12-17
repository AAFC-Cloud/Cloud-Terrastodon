use crate::AgentShellCommand;
use crate::RepoListArgs;
use crate::RepoSetArgs;
use crate::RepoShowArgs;
use crate::RepoStore;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use facet::Facet;
#[derive(Debug, Facet)]
pub struct RepoArgs {
    #[facet(figue::subcommand)]
    pub command: RepoCommand,
}
#[derive(Debug, Facet)]
#[repr(u8)]
pub enum RepoCommand {
    /// Resolve a configured checkout.
    Show(RepoShowArgs),
    /// Record a Git root without granting access.
    Set(RepoSetArgs),
    /// List configured repository locations.
    List(RepoListArgs),
}
impl RepoArgs {
    pub(crate) fn prepare(&self) -> Result<&'static AgentShellCommand> {
        match &self.command {
            RepoCommand::Show(a) => AgentShellCommand::for_args(a),
            RepoCommand::Set(a) => AgentShellCommand::for_args(a),
            RepoCommand::List(a) => AgentShellCommand::for_args(a),
        }
    }
    pub(crate) fn invoke(self, store: RepoStore) -> Result<CliOutput> {
        match self.command {
            RepoCommand::Show(a) => Ok(CliOutput::facet(
                store.show(a.name.as_deref().unwrap_or("cloud-terrastodon"))?,
            )),
            RepoCommand::Set(a) => Ok(CliOutput::facet(
                store.set(a.name.as_deref().unwrap_or("cloud-terrastodon"), &a.path)?,
            )),
            RepoCommand::List(_) => Ok(CliOutput::facet(store.list()?)),
        }
    }
}
