use crate::AgentShellCommand;
use crate::StandaloneShellEchoArgs;
use crate::StandaloneShellTimeArgs;
use crate::standalone_shell_limit_cli::StandaloneShellLimitArgs;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_azure_cli::AzureArgs;
use cloud_terrastodon_azure_cli::AzureCommand;
use cloud_terrastodon_azure_cli::resource_group::AzureResourceGroupArgs;
use cloud_terrastodon_azure_cli::resource_group::AzureResourceGroupCommand;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use eyre::WrapErr;
use eyre::bail;
use facet::Facet;

/// Arguments for one command in the standalone Cloud Terrastodon shell.
#[derive(Facet)]
pub struct CloudTerrastodonStandaloneShellArgs {
    #[facet(figue::subcommand)]
    pub command: CloudTerrastodonStandaloneShellCommand,
}

#[derive(Facet)]
#[repr(u8)]
pub enum CloudTerrastodonStandaloneShellCommand {
    /// Parse an Azure command using the Cloud Terrastodon Azure CLI schema.
    #[facet(figue::alias = "az")]
    Azure(AzureArgs),
    /// Return the supplied text, or pass through the previous result when no text is given.
    Echo(StandaloneShellEchoArgs),
    /// Take the first N rows of the previous command's output.
    #[facet(figue::alias = "top")]
    Limit(StandaloneShellLimitArgs),
    /// Return the current date and time.
    #[facet(figue::alias = "date")]
    Time(StandaloneShellTimeArgs),
}

impl CloudTerrastodonStandaloneShellArgs {
    pub(crate) async fn prepare(
        &mut self,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<(&'static AgentShellCommand, String, bool)> {
        match &mut self.command {
            CloudTerrastodonStandaloneShellCommand::Echo(args) => {
                let command = AgentShellCommand::for_args(args)?;
                let summary = if args.text.is_empty() {
                    command.name.clone()
                } else {
                    format!("{} {:?}", command.name, args.text.join(" "))
                };
                Ok((command, summary, false))
            }
            CloudTerrastodonStandaloneShellCommand::Limit(args) => {
                args.validate()?;
                let command = AgentShellCommand::for_args(args)?;
                Ok((command, format!("{} {}", command.name, args.count), false))
            }
            CloudTerrastodonStandaloneShellCommand::Time(args) => {
                let command = AgentShellCommand::for_args(args)?;
                Ok((command, command.name.clone(), false))
            }
            CloudTerrastodonStandaloneShellCommand::Azure(AzureArgs {
                command:
                    AzureCommand::ResourceGroup(AzureResourceGroupArgs {
                        command: AzureResourceGroupCommand::List(args),
                    }),
            }) => {
                let command = AgentShellCommand::for_args(args)?;
                let authentication = args
                    .authentication
                    .resolve(executor)
                    .await
                    .wrap_err("resolving the standalone shell's Azure identity")?;
                let summary = format!(
                    "{} --tenant {} --account {} --auth-source {}",
                    command.name,
                    authentication.tenant_id,
                    authentication.account_id,
                    authentication.auth_source,
                );
                // Bind the canonical identity that will be shown at approval to the actual CLI args.
                args.authentication = authentication.into();
                Ok((command, summary, true))
            }
            CloudTerrastodonStandaloneShellCommand::Azure(_) => {
                bail!("the standalone shell supports only 'az resource-group list' for Azure");
            }
        }
    }

    /// Invoke one command with the optional result of the previous command.
    pub(crate) async fn invoke(
        self,
        executor: &CloudTerrastodonExecutor,
        input: Option<CliOutput>,
    ) -> Result<CliOutput> {
        match self.command {
            CloudTerrastodonStandaloneShellCommand::Echo(args) => args.invoke(input),
            CloudTerrastodonStandaloneShellCommand::Limit(args) => {
                args.invoke(input, executor.cancellation())
            }
            CloudTerrastodonStandaloneShellCommand::Time(args) => args.invoke(),
            CloudTerrastodonStandaloneShellCommand::Azure(AzureArgs {
                command:
                    AzureCommand::ResourceGroup(AzureResourceGroupArgs {
                        command: AzureResourceGroupCommand::List(args),
                    }),
            }) => {
                // This leaf can run on the background worker. The full CLI also contains
                // commands with thread-bound futures.
                drop(input);
                Box::pin(args.invoke(executor)).await
            }
            CloudTerrastodonStandaloneShellCommand::Azure(_) => {
                bail!("the standalone shell supports only 'az resource-group list' for Azure");
            }
        }
    }
}
