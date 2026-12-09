use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_azure::AzureTenantId;
use cloud_terrastodon_azure::get_default_tenant_id;
use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::SingleActionSubspace;
use eyre::Result;
use facet::Facet;
use facet::Shape;
use std::io::Error;
use std::io::ErrorKind;

/// Show the default tenant saved by `ct az tenant default`.
#[derive(Facet, Debug, Clone)]
pub struct AzureTenantShowDefaultArgs {}

impl Operation for AzureTenantShowDefaultArgs {
    type Subspace = SingleActionSubspace;
    type Output = Option<AzureTenantId>;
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

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move { Self::show_default(executor.cancellation()).await })
    }
}

impl AzureTenantShowDefaultArgs {
    async fn show_default(cancellation: &CancellationScope) -> Result<Option<AzureTenantId>> {
        match get_default_tenant_id(cancellation).await {
            Ok(tenant) => Ok(Some(tenant)),
            Err(error)
                if error
                    .downcast_ref::<Error>()
                    .is_some_and(|source| source.kind() == ErrorKind::NotFound) =>
            {
                Ok(None)
            }
            Err(error) => Err(error),
        }
    }

    pub async fn invoke(self, cancellation: &CancellationScope) -> Result<CliOutput> {
        Ok(CliOutput::facet(Self::show_default(cancellation).await?))
    }
}

cloud_terrastodon_registry::register_thing!(AzureTenantShowDefaultArgs);
cloud_terrastodon_registry::register_operation!(
    AzureTenantShowDefaultArgs,
    cli {
        ask_by_default: true,
    },
);
