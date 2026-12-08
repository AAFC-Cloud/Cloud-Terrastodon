use super::SourceHuntArgs;
use cloud_terrastodon_app::CliFamily;
use cloud_terrastodon_app::CliFamilyFuture;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;

/// Inspect source code stored in local repositories.
#[derive(Debug, Clone, Facet)]
pub struct SourceArgs {
    #[facet(figue::subcommand)]
    pub command: SourceCommand,
}

impl SourceArgs {
    pub async fn invoke(self, cancellation: &CancellationScope) -> Result<CliOutput> {
        self.command.invoke(cancellation).await
    }
}

/// Local source discovery operations.
#[derive(Debug, Clone, Facet)]
#[repr(u8)]
pub enum SourceCommand {
    /// Find Git repositories recursively and summarize file extensions and authors.
    Hunt(SourceHuntArgs),
}

impl SourceCommand {
    pub async fn invoke(self, cancellation: &CancellationScope) -> Result<CliOutput> {
        match self {
            Self::Hunt(args) => Box::pin(args.invoke(cancellation)).await,
        }
    }
}

cloud_terrastodon_registry::register_thing!(SourceArgs);
cloud_terrastodon_registry::register_thing!(SourceCommand);

impl CliFamily for SourceArgs {
    fn invoke_family<'a>(&'a self, executor: &'a CloudTerrastodonExecutor) -> CliFamilyFuture<'a> {
        Box::pin(self.clone().invoke(executor.cancellation()))
    }
}

cloud_terrastodon_app::register_cli_family!(SourceArgs, "source", &[]);
