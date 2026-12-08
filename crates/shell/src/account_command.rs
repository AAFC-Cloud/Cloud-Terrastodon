use crate::AgentShellCommand;
use crate::account_login_command::AccountLoginCommand;
use crate::shell_pipeline_shape::ShellPipelineShape;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AccountListArgs;
use cloud_terrastodon_auth_cli::AccountLoginAzureArgs;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;

/// Inspect and sign in to configured Cloud Terrastodon accounts.
#[derive(Facet)]
pub struct AccountCommand {
    #[facet(figue::subcommand)]
    pub command: AccountSubcommand,
}

#[derive(Facet)]
#[repr(u8)]
pub enum AccountSubcommand {
    /// List configured account IDs, aliases, namespaces, preferred sources, and principals.
    List(AccountListArgs),
    /// Request interactive sign-in for a registered account and explicit source.
    Login(AccountLoginCommand),
}

impl AccountCommand {
    pub(crate) fn azure_login(&self) -> Option<&AccountLoginAzureArgs> {
        match &self.command {
            AccountSubcommand::Login(args) => Some(args.azure()),
            AccountSubcommand::List(_) => None,
        }
    }

    pub(crate) fn static_source_shape(&self) -> Option<ShellPipelineShape> {
        match &self.command {
            AccountSubcommand::List(args) => {
                Some(ShellPipelineShape::reflected(args.static_source_shape()))
            }
            AccountSubcommand::Login(_) => None,
        }
    }

    pub(crate) fn prepare(
        &self,
        approval_notes: &mut Vec<&'static str>,
    ) -> Result<(&'static AgentShellCommand, String, bool)> {
        match &self.command {
            AccountSubcommand::List(args) => {
                let command = AgentShellCommand::for_args(args)?;
                let note = "Reads configured account IDs, aliases, namespaces, preferred sources, and principals.";
                if !approval_notes.contains(&note) {
                    approval_notes.push(note);
                }
                Ok((command, command.name.clone(), false))
            }
            AccountSubcommand::Login(args) => args.prepare(),
        }
    }

    pub(crate) async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        match self.command {
            AccountSubcommand::List(args) => args.invoke(executor).await,
            AccountSubcommand::Login(args) => Box::pin(args.invoke(executor)).await,
        }
    }
}
