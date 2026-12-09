use cloud_terrastodon_app::CancellationScope;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_execution::action_subspace_ref;
use cloud_terrastodon_ollama::OllamaServerStartRequest;
use cloud_terrastodon_ollama_types::OllamaServerUrl;
use cloud_terrastodon_ollama_types::OllamaServerVersionResponse;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::SingleActionSubspace;
use eyre::Result;
use facet::Facet;
use facet::Shape;
use std::io::Write;

/// Start Ollama at its default loopback address, independently of Cloud Terrastodon.
#[derive(Debug, Clone, Facet)]
pub struct OllamaServerStartArgs {}

impl OllamaServerStartArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet_with_text(
            self.execute(executor).await?,
            write_server_ready,
        ))
    }
}

impl Operation for OllamaServerStartArgs {
    type Subspace = SingleActionSubspace;
    type Output = OllamaServerVersionResponse;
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
            [action_subspace_ref::<OllamaServerStartRequest>(SingleActionSubspace::Default)],
        )
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move { OllamaServerStartRequest.execute(&executor).await })
    }
}

fn write_server_ready(
    ready: &OllamaServerVersionResponse,
    writer: &mut dyn Write,
    _cancellation: &CancellationScope,
) -> Result<()> {
    let server = OllamaServerUrl::local()?;
    write!(writer, "Ollama {} is ready at {server}", ready.version)?;
    Ok(())
}

cloud_terrastodon_registry::register_thing!(OllamaServerStartArgs);

cloud_terrastodon_registry::register_operation!(
    OllamaServerStartArgs,
    cli {
        ask_by_default: true,
    },
);

cloud_terrastodon_app::register_cli_text_formatter!(
    OllamaServerStartArgs,
    OllamaServerVersionResponse,
    write_server_ready
);
