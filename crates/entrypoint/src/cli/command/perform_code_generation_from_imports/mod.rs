use crate::noninteractive::perform_import;
use crate::noninteractive::process_generated;
use cloud_terrastodon_auth_cli::AzureAuthenticationArgs;
use cloud_terrastodon_azure::EntraDirectoryObjectsByIdsRequest;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_execution::ResolvedAuthenticationScope;
use cloud_terrastodon_execution::legacy_request_subspace_ref;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::SingleActionSubspace;
use eyre::Result;
use eyre::WrapErr;
use facet::Facet;
use facet::Shape;

/// Perform code-generation from existing import definitions.
#[derive(Facet, Debug, Clone, Default)]
pub struct PerformCodeGenerationFromImportsArgs {
    #[facet(flatten)]
    pub authentication: AzureAuthenticationArgs,
}

impl PerformCodeGenerationFromImportsArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<()> {
        let cancellation = executor.cancellation();
        let authentication = self.authentication.resolve(executor).await?;
        perform_import(cancellation).await?;
        process_generated(&authentication, executor).await?;
        Ok(())
    }
}

impl Operation for PerformCodeGenerationFromImportsArgs {
    type Subspace = SingleActionSubspace;
    type Output = ();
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
            &[Effect::Read, Effect::Write],
            [legacy_request_subspace_ref::<
                EntraDirectoryObjectsByIdsRequest,
            >()],
        )
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move { Self::invoke(self, &executor).await })
    }
}

async fn prepare_perform_code_generation_from_imports(
    args: &mut PerformCodeGenerationFromImportsArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(executor)
        .await
        .wrap_err("resolving the standalone shell's Azure identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(PerformCodeGenerationFromImportsArgs);
cloud_terrastodon_registry::register_operation!(
    PerformCodeGenerationFromImportsArgs,
    cli {
        ask_by_default: true,
    },
);
cloud_terrastodon_app::register_cli_prepare!(
    PerformCodeGenerationFromImportsArgs,
    prepare_perform_code_generation_from_imports
);
