use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_pathing::AppDir;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::SingleActionSubspace;
use eyre::Result;
use facet::Facet;
use facet::Shape;
use tokio::io::AsyncWriteExt;
use tokio::io::stdout;

/// Retrieve the path to a well-known application directory.
#[derive(Facet, Debug, Clone)]
pub struct GetPathArgs {
    /// The application directory to resolve.
    #[facet(figue::positional)]
    pub dir: AppDir,
}

impl GetPathArgs {
    pub async fn invoke(self, _cancellation: &CancellationScope) -> Result<()> {
        let mut out = stdout();
        out.write_all(self.dir.as_path_buf().as_os_str().as_encoded_bytes())
            .await?;
        out.flush().await?;

        Ok(())
    }
}

impl Operation for GetPathArgs {
    type Subspace = SingleActionSubspace;
    type Output = String;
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
        ActionSubspaceSpec::leaf(&[Effect::Read])
    }

    fn invoke<'a>(self, _executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move { Ok(self.dir.as_path_buf().to_string_lossy().into_owned()) })
    }
}

cloud_terrastodon_registry::register_thing!(GetPathArgs);

cloud_terrastodon_registry::register_operation!(
    GetPathArgs,
    cli {
        ask_by_default: true,
    },
);
