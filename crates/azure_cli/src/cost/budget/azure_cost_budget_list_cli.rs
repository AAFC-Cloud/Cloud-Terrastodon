use crate::cost::AzureCostManagementGroupArgumentCli;
use crate::cost::AzureCostResourceGroupArgumentCli;
use crate::cost::AzureCostSubscriptionArgumentCli;
use crate::cost::scope::resolve_cost_scope;
use crate::cost::scope::validate_cost_scope_flags;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureAuthenticationArgs;
use cloud_terrastodon_azure::AzureBudget;
use cloud_terrastodon_azure::AzureBudgetListRequest;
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

/// List Azure Consumption budgets for a subscription, resource group, management group, or tenant root.
#[derive(Debug, Clone, Facet)]
pub struct AzureCostBudgetListArgs {
    #[facet(flatten)]
    pub authentication: AzureAuthenticationArgs,
    /// Subscription ID scope. Omit all scope flags to list budgets on the tenant's root management group.
    #[facet(figue::named)]
    pub subscription: Option<AzureCostSubscriptionArgumentCli>,
    /// Resource group name scope (requires `--subscription`).
    #[facet(figue::named)]
    pub resource_group: Option<AzureCostResourceGroupArgumentCli>,
    /// Management group ID or name scope (cannot be combined with `--subscription`).
    #[facet(figue::named)]
    pub management_group: Option<AzureCostManagementGroupArgumentCli>,
    /// Refresh cached Consumption budget responses for the selected scope.
    #[facet(
        figue::named,
        figue::alias = "skip-cache",
        figue::alias = "clean",
        default = false
    )]
    pub no_cache: bool,
}

impl Operation for AzureCostBudgetListArgs {
    type Subspace = SingleActionSubspace;
    type Output = Vec<AzureBudget>;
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
            [action_subspace_ref::<AzureBudgetListRequest>(
                SingleActionSubspace::Default,
            )],
        )
    }

    fn validate(&self) -> Result<()> {
        validate_cost_scope_flags(
            self.subscription.as_ref(),
            self.resource_group.as_ref(),
            self.management_group.as_ref(),
        )
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            let authentication = self.authentication.resolve(&executor).await?;
            let scope = resolve_cost_scope(
                self.subscription,
                self.resource_group,
                self.management_group,
                authentication.tenant_id,
            )?;
            AzureBudgetListRequest {
                authentication,
                scope: Some(scope),
            }
            .execute(&executor)
            .with_invalidation(self.no_cache)
            .await
        })
    }
}

impl AzureCostBudgetListArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.execute(executor).await?))
    }
}

async fn prepare_cost_budget_list(
    args: &mut AzureCostBudgetListArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(executor)
        .await
        .wrap_err("resolving the standalone shell's Azure identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureCostBudgetListArgs);
cloud_terrastodon_registry::register_operation!(AzureCostBudgetListArgs, cli);
cloud_terrastodon_app::register_cli_prepare!(AzureCostBudgetListArgs, prepare_cost_budget_list);
