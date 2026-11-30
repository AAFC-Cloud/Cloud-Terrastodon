use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_shell::CloudTerrastodonShellExpression;
use eyre::Result;
use facet::Facet;

/// Execute a shell expression using the same command grammar as Agent Chat.
#[derive(Debug, Facet)]
pub struct OllamaShellArgs {
    /// Shell expression to run, passed as one quoted argument.
    #[facet(figue::positional)]
    pub pipeline: String,
}

impl OllamaShellArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        self.pipeline
            .parse::<CloudTerrastodonShellExpression>()?
            .invoke(executor)
            .await
    }
}
