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
use cloud_terrastodon_azure::AzureCostRow;
use cloud_terrastodon_azure::AzureCostRowsRequest;
use cloud_terrastodon_azure::CostManagementGroupBy;
use cloud_terrastodon_azure::CostManagementQueryDatasetGranularityType;
use cloud_terrastodon_azure::CostManagementQueryDefinition;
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
use eyre::ensure;
use facet::Facet;
use facet::Shape;
use jiff::civil::Date;
use std::borrow::Cow;

/// Query Azure Cost Management spend and return typed cost rows.
#[derive(Debug, Clone, Facet)]
pub struct AzureCostQueryArgs {
    #[facet(flatten)]
    pub authentication: AzureAuthenticationArgs,
    /// Subscription ID scope. Omit all scope flags to query the tenant's root management group.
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
    /// Inclusive UTC start date (`YYYY-MM-DD`) for custom timeframe queries.
    #[facet(figue::named)]
    pub from: Option<Date>,
    /// Inclusive UTC end date (`YYYY-MM-DD`) for custom timeframe queries.
    #[facet(figue::named)]
    pub to: Option<Date>,
    /// Row granularity (`daily`, `monthly`, or `none`). Defaults to `daily` when ungrouped, or `none` when `--group-by` is set.
    #[facet(figue::named)]
    pub granularity: Option<AzureCostGranularityCli>,
    /// Grouping dimensions (repeatable, up to 2): `none`, `resource`, `resource-group`, `resource-type`, `service-name`, `service-tier`, `location`, `meter`, `meter-category`, `charge-type`, `subscription`.
    #[facet(figue::named, default)]
    pub group_by: Vec<CostManagementGroupBy>,
    /// Cost metric to query (`actual-cost`, `amortized-cost`, or `usage`). Defaults to `actual-cost`.
    #[facet(figue::named, default)]
    pub cost_type: AzureCostTypeCli,
    /// Refresh cached Cost Management query responses for the selected scope.
    #[facet(
        figue::named,
        figue::alias = "skip-cache",
        figue::alias = "clean",
        default = false
    )]
    pub no_cache: bool,
}

impl AzureCostQueryArgs {
    fn build_query_definition(&self) -> Result<CostManagementQueryDefinition> {
        let (timeframe, time_period) =
            resolve_timeframe_and_period(self.timeframe, self.from, self.to)?;
        let active_groupings = self
            .group_by
            .iter()
            .copied()
            .filter(|dim| *dim != CostManagementGroupBy::None)
            .collect::<Vec<_>>();
        ensure!(
            active_groupings.len() <= 2,
            "Azure Cost Management supports at most 2 --group-by dimensions"
        );
        let granularity = match self.granularity {
            Some(granularity) => granularity.into(),
            None if active_groupings.is_empty() => CostManagementQueryDatasetGranularityType::Daily,
            None => CostManagementQueryDatasetGranularityType::None,
        };
        CostManagementQueryDefinition::new(
            self.cost_type.into(),
            timeframe,
            time_period,
            granularity,
            &active_groupings,
        )
    }

    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.execute(executor).await?))
    }
}

impl Operation for AzureCostQueryArgs {
    type Subspace = SingleActionSubspace;
    type Output = Vec<AzureCostRow>;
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
            [action_subspace_ref::<AzureCostRowsRequest<'static>>(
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
        self.build_query_definition()?;
        Ok(())
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            let query = self.build_query_definition()?;
            let authentication = self.authentication.resolve(&executor).await?;
            let scope = resolve_cost_scope(
                self.subscription,
                self.resource_group,
                self.management_group,
                authentication.tenant_id,
            )?;
            AzureCostRowsRequest {
                authentication,
                scope: Some(scope),
                query: Cow::Owned(query),
            }
            .execute(&executor)
            .with_invalidation(self.no_cache)
            .await
        })
    }
}

async fn prepare_cost_query(
    args: &mut AzureCostQueryArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(executor)
        .await
        .wrap_err("resolving the standalone shell's Azure identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureCostQueryArgs);
cloud_terrastodon_registry::register_operation!(AzureCostQueryArgs, cli);
cloud_terrastodon_app::register_cli_prepare!(AzureCostQueryArgs, prepare_cost_query);

#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_azure::CostManagementExportType;
    use cloud_terrastodon_azure::CostManagementTimeframeType;
    use facet::Facet;

    #[derive(Debug, Facet)]
    struct ParseArgs {
        #[facet(flatten)]
        args: AzureCostQueryArgs,
    }

    fn parse(arguments: &[&str]) -> Result<AzureCostQueryArgs> {
        let config = figue::builder::<ParseArgs>()
            .map_err(|error| eyre::eyre!("{error}"))?
            .cli(|cli| {
                cli.args_os(arguments.iter().map(std::ffi::OsString::from))
                    .strict()
            })
            .build();
        figue::Driver::new(config)
            .run()
            .into_result()
            .map(|out| out.value.args)
            .map_err(|error| eyre::eyre!("{error}"))
    }

    #[test]
    fn validates_query_scope_and_timeframe_rules() -> Result<()> {
        let default_args = parse(&[])?;
        let def = default_args.build_query_definition()?;
        assert_eq!(
            def.timeframe,
            CostManagementTimeframeType::BillingMonthToDate
        );
        assert_eq!(def.kind, CostManagementExportType::ActualCost);
        assert_eq!(
            def.dataset.granularity,
            CostManagementQueryDatasetGranularityType::Daily
        );
        assert!(def.time_period.is_none());

        let grouped = parse(&[
            "--subscription",
            "00000000-0000-0000-0000-000000000001",
            "--resource-group",
            "prod-rg",
            "--group-by",
            "service-name",
            "--cost-type",
            "amortized-cost",
            "--from",
            "2026-01-01",
            "--to",
            "2026-01-31",
            "--no-cache",
        ])?;
        grouped.validate()?;
        let def = grouped.build_query_definition()?;
        assert_eq!(def.timeframe, CostManagementTimeframeType::Custom);
        assert_eq!(def.kind, CostManagementExportType::AmortizedCost);
        assert_eq!(
            def.dataset.granularity,
            CostManagementQueryDatasetGranularityType::None
        );
        assert!(def.time_period.is_some());
        assert!(grouped.no_cache);

        let rg_without_sub = parse(&["--resource-group", "orphan-rg"])?;
        assert!(rg_without_sub.validate().is_err());

        let conflicting_scope = parse(&[
            "--subscription",
            "00000000-0000-0000-0000-000000000001",
            "--management-group",
            "root-mg",
        ])?;
        assert!(conflicting_scope.validate().is_err());

        let conflicting_timeframe = parse(&[
            "--timeframe",
            "month-to-date",
            "--from",
            "2026-01-01",
            "--to",
            "2026-01-31",
        ])?;
        assert!(conflicting_timeframe.validate().is_err());
        Ok(())
    }
}
