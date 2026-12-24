use super::mod_command::ModCommand;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use eyre::bail;
use facet::Facet;

#[derive(Debug, Facet)]
pub struct ModArgs {
    #[facet(figue::subcommand)]
    pub command: ModCommand,
}

impl ModArgs {
    /// Only the host's native command dispatcher enters here. Composed
    /// invocations use the registered Operation and executor admission.
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        match self.command {
            ModCommand::Event(args) => args.invoke(executor).await,
            command => {
                tokio::task::spawn_blocking(move || match command {
                    ModCommand::List(args) => args.run(true).map(CliOutput::facet),
                    ModCommand::Inspect(args) => args.run(true).map(CliOutput::facet),
                    ModCommand::Add(args) => args.run(true).map(CliOutput::facet),
                    ModCommand::Discover(args) => args.run(true).map(CliOutput::facet),
                    ModCommand::Permit(args) => args.run(true).map(CliOutput::facet),
                    ModCommand::Activate(args) => args.run(true).map(CliOutput::facet),
                    ModCommand::Deactivate(args) => args.run(true).map(CliOutput::facet),
                    ModCommand::Revoke(args) => args.run(true).map(CliOutput::facet),
                    ModCommand::Remove(args) => args.run(true).map(CliOutput::facet),
                    ModCommand::Prune(args) => args.run(true).map(CliOutput::facet),
                    ModCommand::Event(_) => {
                        bail!("mod event watch requires the executor");
                    }
                })
                .await?
            }
        }
    }
}
