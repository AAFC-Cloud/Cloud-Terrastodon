use super::AzureCostGranularityCli;
use super::AzureCostManagementGroupArgumentCli;
use super::AzureCostResourceGroupArgumentCli;
use super::AzureCostSubscriptionArgumentCli;
use super::AzureCostTimeframeCli;
use super::AzureCostTypeCli;
use super::scope::resolve_cost_scope;
use super::scope::resolve_timeframe_and_period;
use super::scope::validate_cost_scope_flags;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureAuthenticationArgs;
use cloud_terrastodon_azure::AzureCostForecastRequest;
use cloud_terrastodon_azure::AzureCostForecastRow;
use cloud_terrastodon_azure::CostManagementForecastDefinition;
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
use jiff::civil::Date;
use std::borrow::Cow;

/// Forecast Azure spend using Cost Management Forecast API.
#[derive(Debug, Clone, Facet)]
pub struct AzureCostForecastArgs {
    #[facet(flatten)]
    pub authentication: AzureAuthenticationArgs,
    /// Subscription ID scope. Omit all scope flags to forecast the tenant's root management group.
    #[facet(figue::named)]
    pub subscription: Option<AzureCostSubscriptionArgumentCli>,
    /// Resource group name scope (requires `--subscription`).
    #[facet(figue::named)]
    pub resource_group: Option<AzureCostResourceGroupArgumentCli>,
    /// Management group ID or name scope (cannot be combined with `--subscription`).
    #[facet(figue::named)]
    pub management_group: Option<AzureCostManagementGroupArgumentCli>,
    /// Predefined or custom timeframe. Defaults to `billing-month-to-date`, or `custom` when `--from`/`--to` are supplied.
    #[facet(figue::named)]
    pub timeframe: Option<AzureCostTimeframeCli>,
    /// Inclusive UTC start date (`YYYY-MM-DD`) for custom timeframe forecasts.
    #[facet(figue::named)]
    pub from: Option<Date>,
    /// Inclusive UTC end date (`YYYY-MM-DD`) for custom timeframe forecasts.
    #[facet(figue::named)]
    pub to: Option<Date>,
    /// Forecast row granularity (`daily`, `monthly`, or `none`). Defaults to `daily`.
    #[facet(figue::named, default = AzureCostGranularityCli::Daily)]
    pub granularity: AzureCostGranularityCli,
    /// Cost metric to forecast (`actual-cost`, `amortized-cost`, or `usage`). Defaults to `actual-cost`.
    #[facet(figue::named, default)]
    pub cost_type: AzureCostTypeCli,
    /// Include actual cost entries alongside forecasted rows.
    #[facet(figue::named, default = false)]
    pub include_actual_cost: bool,
    /// Include fresh partial cost entries for the current period.
    #[facet(figue::named, default = false)]
    pub include_fresh_partial_cost: bool,
    /// Refresh cached Cost Management forecast responses for the selected scope.
    #[facet(
        figue::named,
        figue::alias = "skip-cache",
        figue::alias = "clean",
        default = false
    )]
    pub no_cache: bool,
}

impl AzureCostForecastArgs {
    fn build_forecast_definition(&self) -> Result<CostManagementForecastDefinition> {
        let (timeframe, time_period) =
            resolve_timeframe_and_period(self.timeframe, self.from, self.to)?;
        CostManagementForecastDefinition::new(
            self.cost_type.into(),
            timeframe,
            time_period,
            self.granularity.into(),
            self.include_actual_cost,
            self.include_fresh_partial_cost,
        )
    }

    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.execute(executor).await?))
    }
}

impl Operation for AzureCostForecastArgs {
    type Subspace = SingleActionSubspace;
    type Output = Vec<AzureCostForecastRow>;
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
            [action_subspace_ref::<AzureCostForecastRequest<'static>>(
                SingleActionSubspace::Default,
            )],
        )
    }

    fn validate(&self) -> Result<()> {
        validate_cost_scope_flags(
            self.subscription.as_ref(),
            self.resource_group.as_ref(),
            self.management_group.as_ref(),
        )?;
        self.build_forecast_definition()?;
        Ok(())
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            let forecast = self.build_forecast_definition()?;
            let authentication = self.authentication.resolve(&executor).await?;
            let scope = resolve_cost_scope(
                self.subscription,
                self.resource_group,
                self.management_group,
                authentication.tenant_id,
            )?;
            AzureCostForecastRequest {
                authentication,
                scope: Some(scope),
                forecast: Cow::Owned(forecast),
            }
            .execute(&executor)
            .with_invalidation(self.no_cache)
            .await
        })
    }
}

async fn prepare_cost_forecast(
    args: &mut AzureCostForecastArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(executor)
        .await
        .wrap_err("resolving the standalone shell's Azure identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureCostForecastArgs);
cloud_terrastodon_registry::register_operation!(AzureCostForecastArgs, cli);
cloud_terrastodon_app::register_cli_prepare!(AzureCostForecastArgs, prepare_cost_forecast);
