use crate::AgentShellCommand;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::ExecutionOrigin;
use eyre::Result;
use eyre::ensure;
use facet::Facet;

#[derive(Debug, Facet)]
pub struct AgentRepoArgs {
    #[facet(figue::subcommand)]
    pub command: AgentRepoCommand,
}

#[derive(Debug, Facet)]
#[repr(u8)]
pub enum AgentRepoCommand {
    /// Show the configured source root.
    Show(crate::AgentRepoShowArgs),
    /// Choose the CT checkout or record a named Git location without granting file access.
    Set(crate::AgentRepoSetArgs),
    /// Read numbered Rust source lines under crates/ (defaults to 80, maximum 300).
    Read(crate::AgentRepoReadArgs),
}

impl AgentRepoArgs {
    pub(crate) fn prepare(&self) -> Result<&'static AgentShellCommand> {
        match &self.command {
            AgentRepoCommand::Show(args) => AgentShellCommand::for_args(args),
            AgentRepoCommand::Set(args) => AgentShellCommand::for_args(args),
            AgentRepoCommand::Read(args) => AgentShellCommand::for_args(args),
        }
    }

    pub(crate) fn invoke(
        self,
        store: &crate::AgentApprovalStore,
        origin: ExecutionOrigin,
    ) -> Result<CliOutput> {
        let text = match self.command {
            AgentRepoCommand::Show(args) => match args.name {
                Some(name) => store.repo_location(&name)?,
                None => store.checkout()?,
            }
            .display()
            .to_string(),
            AgentRepoCommand::Set(args) => {
                ensure!(
                    origin == ExecutionOrigin::User,
                    "Only the user may select a checkout"
                );
                if let Some(name) = args.name {
                    store
                        .set_repo_location(&name, &args.path)?
                        .display()
                        .to_string()
                } else {
                    store.set_checkout(&args.path)?;
                    store.checkout()?.display().to_string()
                }
            }
            AgentRepoCommand::Read(args) => crate::agent_repo::source(
                &store.checkout()?,
                &args.path,
                args.line.unwrap_or(1),
                args.count.unwrap_or(80),
            )?,
        };
        Ok(crate::AgentPromptShowArgs::output(text))
    }
}
