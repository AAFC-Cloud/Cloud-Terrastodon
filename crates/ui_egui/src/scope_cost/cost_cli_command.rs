use crate::portal_address::format_shell_command;
use crate::portal_resource_scope::PortalResourceScope;
use crate::scope_cost::cost_analysis_state::CostAnalysisState;
use crate::scope_cost::cost_group_by_option::CostGroupByOption;
use cloud_terrastodon_auth_cli::AzureAuthenticationArgs;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountAlias;
use cloud_terrastodon_azure::CostManagementExportType;
use cloud_terrastodon_azure::CostManagementTimeframeType;
use cloud_terrastodon_azure_cli::cost::AzureBillingInvoiceListArgs;
use cloud_terrastodon_azure_cli::cost::AzureCostAlertListArgs;
use cloud_terrastodon_azure_cli::cost::AzureCostBudgetListArgs;
use cloud_terrastodon_azure_cli::cost::AzureCostManagementGroupArgumentCli;
use cloud_terrastodon_azure_cli::cost::AzureCostQueryArgs;
use cloud_terrastodon_azure_cli::cost::AzureCostResourceGroupArgumentCli;
use cloud_terrastodon_azure_cli::cost::AzureCostSubscriptionArgumentCli;
use cloud_terrastodon_azure_cli::cost::AzureCostTimeframeCli;
use cloud_terrastodon_azure_cli::cost::AzureCostTypeCli;
use cloud_terrastodon_cli_types::CloudTerrastodonAccountArgument;
use eyre::Result;

fn auth_args(
    selection: Option<AzureBearerAuthenticationSelection>,
    account_alias: Option<&CloudTerrastodonAccountAlias>,
) -> AzureAuthenticationArgs {
    let Some(selection) = selection else {
        return AzureAuthenticationArgs::default();
    };
    let account = account_alias.cloned().map_or(
        CloudTerrastodonAccountArgument::Id(selection.account_id),
        CloudTerrastodonAccountArgument::Alias,
    );
    AzureAuthenticationArgs {
        tenant: Some(selection.tenant_id.into()),
        account: Some(account),
        auth_source: selection.auth_source.into(),
    }
}

type CostScopeCliFlags = (
    Option<AzureCostSubscriptionArgumentCli>,
    Option<AzureCostResourceGroupArgumentCli>,
    Option<AzureCostManagementGroupArgumentCli>,
);

fn scope_flags(scope: &PortalResourceScope) -> Result<Option<CostScopeCliFlags>> {
    match scope {
        PortalResourceScope::Subscription(id) => {
            Ok(Some((Some(id.to_string().parse()?), None, None)))
        }
        PortalResourceScope::ResourceGroup(id) => Ok(Some((
            Some(id.subscription_id.to_string().parse()?),
            Some(id.resource_group_name.to_string().parse()?),
            None,
        ))),
        PortalResourceScope::ManagementGroup(id) => {
            Ok(Some((None, None, Some(id.name().parse()?))))
        }
        _ => Ok(None),
    }
}

fn to_cli_timeframe(timeframe: CostManagementTimeframeType) -> AzureCostTimeframeCli {
    match timeframe {
        CostManagementTimeframeType::BillingMonthToDate => {
            AzureCostTimeframeCli::BillingMonthToDate
        }
        CostManagementTimeframeType::MonthToDate => AzureCostTimeframeCli::MonthToDate,
        CostManagementTimeframeType::TheLastBillingMonth => {
            AzureCostTimeframeCli::TheLastBillingMonth
        }
        CostManagementTimeframeType::TheLastMonth => AzureCostTimeframeCli::TheLastMonth,
        CostManagementTimeframeType::WeekToDate => AzureCostTimeframeCli::WeekToDate,
        CostManagementTimeframeType::Custom => AzureCostTimeframeCli::Custom,
    }
}

fn to_cli_cost_type(cost_type: CostManagementExportType) -> AzureCostTypeCli {
    match cost_type {
        CostManagementExportType::ActualCost => AzureCostTypeCli::ActualCost,
        CostManagementExportType::AmortizedCost => AzureCostTypeCli::AmortizedCost,
        CostManagementExportType::Usage => AzureCostTypeCli::Usage,
    }
}

/// Format an equivalent `ct az cost query ...` CLI command for the active Cost Analysis state.
pub(crate) fn cost_query_cli_command(
    scope: &PortalResourceScope,
    state: &CostAnalysisState,
    authentication: Option<AzureBearerAuthenticationSelection>,
    account_alias: Option<&CloudTerrastodonAccountAlias>,
) -> Result<Option<String>> {
    let Some((subscription, resource_group, management_group)) = scope_flags(scope)? else {
        return Ok(None);
    };
    let (timeframe, from, to) = if state.timeframe == CostManagementTimeframeType::Custom {
        (
            Some(AzureCostTimeframeCli::Custom),
            state.applied_custom_from,
            state.applied_custom_to,
        )
    } else {
        (Some(to_cli_timeframe(state.timeframe)), None, None)
    };
    let group_by = if state.group_by == CostGroupByOption::None {
        Vec::new()
    } else {
        vec![state.group_by.to_api_group_by()]
    };
    let args = AzureCostQueryArgs {
        authentication: auth_args(authentication, account_alias),
        subscription,
        resource_group,
        management_group,
        timeframe,
        from,
        to,
        granularity: Some(state.granularity.to_cli_granularity()),
        group_by,
        cost_type: to_cli_cost_type(state.cost_type),
        no_cache: false,
    };
    format_shell_command("ct az cost query".to_owned(), &args).map(Some)
}

/// Format an equivalent `ct az cost budget list ...` CLI command for the scope.
pub(crate) fn cost_budget_list_cli_command(
    scope: &PortalResourceScope,
    authentication: Option<AzureBearerAuthenticationSelection>,
    account_alias: Option<&CloudTerrastodonAccountAlias>,
) -> Result<Option<String>> {
    let Some((subscription, resource_group, management_group)) = scope_flags(scope)? else {
        return Ok(None);
    };
    let args = AzureCostBudgetListArgs {
        authentication: auth_args(authentication, account_alias),
        subscription,
        resource_group,
        management_group,
        no_cache: false,
    };
    format_shell_command("ct az cost budget list".to_owned(), &args).map(Some)
}

/// Format an equivalent `ct az cost alert list ...` CLI command for the scope.
pub(crate) fn cost_alert_list_cli_command(
    scope: &PortalResourceScope,
    authentication: Option<AzureBearerAuthenticationSelection>,
    account_alias: Option<&CloudTerrastodonAccountAlias>,
) -> Result<Option<String>> {
    let Some((subscription, resource_group, management_group)) = scope_flags(scope)? else {
        return Ok(None);
    };
    let args = AzureCostAlertListArgs {
        authentication: auth_args(authentication, account_alias),
        subscription,
        resource_group,
        management_group,
        no_cache: false,
    };
    format_shell_command("ct az cost alert list".to_owned(), &args).map(Some)
}

/// Format an equivalent `ct az cost invoice list ...` CLI command for a subscription scope.
pub(crate) fn cost_invoice_list_cli_command(
    scope: &PortalResourceScope,
    authentication: Option<AzureBearerAuthenticationSelection>,
    account_alias: Option<&CloudTerrastodonAccountAlias>,
) -> Result<Option<String>> {
    let PortalResourceScope::Subscription(subscription_id) = scope else {
        return Ok(None);
    };
    let args = AzureBillingInvoiceListArgs {
        authentication: auth_args(authentication, account_alias),
        billing_account: None,
        subscription: Some(subscription_id.to_string().parse()?),
        period_start: None,
        period_end: None,
        no_cache: false,
    };
    format_shell_command("ct az cost invoice list".to_owned(), &args).map(Some)
}
