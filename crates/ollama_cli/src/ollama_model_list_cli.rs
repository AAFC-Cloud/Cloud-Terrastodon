use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_execution::action_subspace_ref;
use cloud_terrastodon_ollama::OllamaModelListRequest;
use cloud_terrastodon_ollama_types::OllamaModel;
use cloud_terrastodon_ollama_types::OllamaServerUrl;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::SingleActionSubspace;
use eyre::Result;
use facet::Facet;
use facet::Shape;

/// List models installed on the selected Ollama server.
#[derive(Debug, Clone, Facet)]
pub struct OllamaModelListArgs {
    /// Loopback Ollama URL. Defaults to http://127.0.0.1:11434.
    #[facet(figue::named)]
    pub host: Option<OllamaServerUrl>,
    /// Refresh the installed model list.
    #[facet(figue::named, default)]
    pub no_cache: bool,
}

impl OllamaModelListArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.execute(executor).await?))
    }
}

impl Operation for OllamaModelListArgs {
    type Subspace = SingleActionSubspace;
    type Output = Vec<OllamaModel>;
    type Error = eyre::Report;

    const OPERATION_SHAPE: &'static Shape = Self::SHAPE;

    fn inspect_arguments<F, R>(&self, inspect: F) -> R
    where
        F: FnOnce(Peek<'_, '_>) -> R,
    {
        inspect(Peek::new(self))
    }

    fn subspace(&self) -> Self::Subspace {
        SingleActionSubspace::Default
    }

    fn subspace_spec(_subspace: Self::Subspace) -> ActionSubspaceSpec {
        ActionSubspaceSpec::new(
            &[],
            [action_subspace_ref::<OllamaModelListRequest>(
                SingleActionSubspace::Default,
            )],
        )
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            OllamaModelListRequest {
                server: self.host.map_or_else(OllamaServerUrl::local, Ok)?,
            }
            .execute(&executor)
            .with_invalidation(self.no_cache)
            .await
        })
    }
}

cloud_terrastodon_registry::register_thing!(OllamaModelListArgs);

cloud_terrastodon_registry::register_operation!(OllamaModelListArgs, cli);
