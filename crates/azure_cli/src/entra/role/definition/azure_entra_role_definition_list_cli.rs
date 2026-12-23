use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureAuthenticationArgs;
use cloud_terrastodon_azure::EntraUnifiedRoleDefinitionListRequest;
use cloud_terrastodon_azure::UnifiedRoleDefinition;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_execution::ResolvedAuthenticationScope;
use cloud_terrastodon_execution::action_subspace_ref;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::SingleActionSubspace;
use eyre::Result;
use eyre::WrapErr;
use facet::Facet;
use facet::Shape;
use std::sync::Arc;
use tracing::info;

/// Arguments for listing Entra role definitions.
#[derive(Facet, Debug, Clone)]
pub struct AzureEntraRoleDefinitionListArgs {
    #[facet(flatten)]
    pub authentication: AzureAuthenticationArgs,
}

impl Operation for AzureEntraRoleDefinitionListArgs {
    type Subspace = SingleActionSubspace;
    type Output = Vec<Arc<UnifiedRoleDefinition>>;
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
            [
                action_subspace_ref::<EntraUnifiedRoleDefinitionListRequest>(
                    SingleActionSubspace::Default,
                ),
            ],
        )
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            let authentication = self.authentication.resolve(&executor).await?;
            info!(tenant_id = %authentication.tenant_id, "Fetching Entra role definitions");
            let mut role_definitions = EntraUnifiedRoleDefinitionListRequest { authentication }
                .execute(&executor)
                .await?
                .into_iter()
                .collect::<Vec<_>>();
            role_definitions.sort_unstable_by(|left, right| {
                left.display_name.cmp(&right.display_name).then_with(|| {
                    left.template_id
                        .to_string()
                        .cmp(&right.template_id.to_string())
                })
            });
            Ok(role_definitions)
        })
    }
}

impl AzureEntraRoleDefinitionListArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.execute(executor).await?))
    }
}

async fn prepare_entra_role_definition_list(
    args: &mut AzureEntraRoleDefinitionListArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(executor)
        .await
        .wrap_err("resolving the standalone shell's Azure identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureEntraRoleDefinitionListArgs);
cloud_terrastodon_registry::register_operation!(AzureEntraRoleDefinitionListArgs, cli);
cloud_terrastodon_app::register_cli_prepare!(
    AzureEntraRoleDefinitionListArgs,
    prepare_entra_role_definition_list
);
