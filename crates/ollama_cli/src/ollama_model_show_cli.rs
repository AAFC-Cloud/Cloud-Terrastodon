use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_execution::action_subspace_ref;
use cloud_terrastodon_ollama::OllamaModelListRequest;
use cloud_terrastodon_ollama::OllamaModelShowRequest;
use cloud_terrastodon_ollama_types::OllamaModelName;
use cloud_terrastodon_ollama_types::OllamaModelShowResponse;
use cloud_terrastodon_ollama_types::OllamaServerUrl;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::SingleActionSubspace;
use eyre::Result;
use facet::Facet;
use facet::Shape;

/// Show a local model's metadata without loading a runner.
#[derive(Debug, Clone, Facet)]
pub struct OllamaModelShowArgs {
    /// An installed model name.
    #[facet(figue::positional)]
    pub model: OllamaModelName,
    /// Loopback Ollama URL. Defaults to http://127.0.0.1:11434.
    #[facet(figue::named)]
    pub host: Option<OllamaServerUrl>,
    /// Inspect a specific runner manifest for a multi-runner model.
    #[facet(figue::named)]
    pub runner: Option<String>,
    /// Refresh the saved model metadata.
    #[facet(figue::named, default)]
    pub no_cache: bool,
}

impl OllamaModelShowArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.execute(executor).await?))
    }
}

impl Operation for OllamaModelShowArgs {
    type Subspace = SingleActionSubspace;
    type Output = OllamaModelShowResponse;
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
            &[Effect::Read],
            [action_subspace_ref::<OllamaModelShowRequest>(SingleActionSubspace::Default)],
        )
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            let server = self.host.map_or_else(OllamaServerUrl::local, Ok)?;
            let model = OllamaModelListRequest {
                server: server.clone(),
            }
            .resolve_local_model(&self.model, &executor)
            .await?;
            executor.cancellation().bail_if_cancelled()?;
            OllamaModelShowRequest {
                server,
                model,
                runner: self.runner,
            }
            .execute(&executor)
            .with_invalidation(self.no_cache)
            .await
        })
    }
}

cloud_terrastodon_registry::register_thing!(OllamaModelShowArgs);

cloud_terrastodon_registry::register_operation!(
    OllamaModelShowArgs,
    cli {
        ask_by_default: true,
    },
);
