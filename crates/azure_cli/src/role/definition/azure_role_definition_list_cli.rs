use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureAuthenticationArgs;
use cloud_terrastodon_azure::AzureRoleDefinitionListRequest;
use cloud_terrastodon_azure::RoleDefinition;
use cloud_terrastodon_azure::RolePermissionAction;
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

/// Arguments for listing Azure role definitions.
#[derive(Facet, Debug, Clone)]
pub struct AzureRoleDefinitionListArgs {
    #[facet(flatten)]
    pub authentication: AzureAuthenticationArgs,

    /// Management plane actions that must be satisfied by a role definition.
    #[facet(figue::named)]
    pub actions: Vec<RolePermissionAction>,
    /// Data plane actions that must be satisfied by a role definition.
    #[facet(figue::named)]
    pub data_actions: Vec<RolePermissionAction>,
}

impl Operation for AzureRoleDefinitionListArgs {
    type Subspace = SingleActionSubspace;
    type Output = Vec<Arc<RoleDefinition>>;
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
            [action_subspace_ref::<AzureRoleDefinitionListRequest>(SingleActionSubspace::Default)],
        )
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            info!("Fetching Azure role definitions");
            let authentication = self.authentication.resolve(&executor).await?;
            let role_definitions = AzureRoleDefinitionListRequest { authentication }
                .execute(&executor)
                .await?;
            let total_count = role_definitions.len();

            let Self {
                authentication: _,
                actions,
                data_actions,
            } = self;
            let filters_active = !actions.is_empty() || !data_actions.is_empty();

            let mut filtered_role_definitions: Vec<_> = role_definitions
                .iter()
                .filter(|role_definition| {
                    if !filters_active {
                        return true;
                    }
                    role_definition.satisfies(&actions, &data_actions)
                })
                .cloned()
                .collect();
            filtered_role_definitions.sort_by_key(|definition| definition.polp_score());
            info!(
                total_count,
                filtered_count = filtered_role_definitions.len(),
                filters_active,
                "Fetched Azure role definitions"
            );

            Ok(filtered_role_definitions)
        })
    }
}

impl AzureRoleDefinitionListArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.execute(executor).await?))
    }
}

async fn prepare_role_definition_list(
    args: &mut AzureRoleDefinitionListArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(executor)
        .await
        .wrap_err("resolving the standalone shell's Azure identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureRoleDefinitionListArgs);
cloud_terrastodon_registry::register_operation!(
    AzureRoleDefinitionListArgs,
    cli {
        ask_by_default: true,
    },
);
cloud_terrastodon_app::register_cli_prepare!(
    AzureRoleDefinitionListArgs,
    prepare_role_definition_list
);
