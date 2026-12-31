use super::AzureCostManagementGroupArgumentCli;
use super::AzureCostResourceGroupArgumentCli;
use super::AzureCostSubscriptionArgumentCli;
use super::AzureCostTimeframeCli;
use cloud_terrastodon_azure::AzureCostScope;
use cloud_terrastodon_azure::AzureResourceGroupId;
use cloud_terrastodon_azure::AzureTenantId;
use cloud_terrastodon_azure::CostManagementQueryTimePeriod;
use cloud_terrastodon_azure::CostManagementTimeframeType;
use eyre::Result;
use eyre::ensure;
use jiff::civil::Date;

/// Validate mutually exclusive scope flags before resolving authentication or executing requests.
pub(crate) fn validate_cost_scope_flags(
    subscription: Option<&AzureCostSubscriptionArgumentCli>,
    resource_group: Option<&AzureCostResourceGroupArgumentCli>,
    management_group: Option<&AzureCostManagementGroupArgumentCli>,
) -> Result<()> {
    if management_group.is_some() {
        ensure!(
            subscription.is_none() && resource_group.is_none(),
            "--management-group cannot be combined with --subscription or --resource-group"
        );
    }
    if resource_group.is_some() {
        ensure!(
            subscription.is_some(),
            "--resource-group requires --subscription"
        );
    }
    Ok(())
}

/// Resolve validated CLI scope flags into an [`AzureCostScope`], defaulting to
/// the authenticated tenant's root management group when no explicit scope is supplied.
pub(crate) fn resolve_cost_scope(
    subscription: Option<AzureCostSubscriptionArgumentCli>,
    resource_group: Option<AzureCostResourceGroupArgumentCli>,
    management_group: Option<AzureCostManagementGroupArgumentCli>,
    tenant_id: AzureTenantId,
) -> Result<AzureCostScope> {
    validate_cost_scope_flags(
        subscription.as_ref(),
        resource_group.as_ref(),
        management_group.as_ref(),
    )?;
    Ok(match (subscription, resource_group, management_group) {
        (Some(sub), Some(rg), None) => AzureCostScope::ResourceGroup(AzureResourceGroupId::new(
            sub.into_subscription_id(),
            rg.into_resource_group_name(),
        )),
        (Some(sub), None, None) => AzureCostScope::Subscription(sub.into_subscription_id()),
        (None, None, Some(mg)) => AzureCostScope::ManagementGroup(mg.into_management_group_id()),
        (None, None, None) => AzureCostScope::TenantRootManagementGroup(tenant_id),
        _ => unreachable!("validate_cost_scope_flags rejected invalid scope combinations"),
    })
}

/// Validate and resolve CLI timeframe + `--from`/`--to` flags into an Azure Cost Management
/// timeframe and optional custom time period.
pub(crate) fn resolve_timeframe_and_period(
    timeframe: Option<AzureCostTimeframeCli>,
    from: Option<Date>,
    to: Option<Date>,
) -> Result<(
    CostManagementTimeframeType,
    Option<CostManagementQueryTimePeriod>,
)> {
    let resolved_timeframe = match timeframe {
        Some(tf) => tf,
        None if from.is_some() || to.is_some() => AzureCostTimeframeCli::Custom,
        None => AzureCostTimeframeCli::BillingMonthToDate,
    };

    match resolved_timeframe {
        AzureCostTimeframeCli::Custom => {
            let (Some(start), Some(end)) = (from, to) else {
                eyre::bail!(
                    "--timeframe custom requires both --from <YYYY-MM-DD> and --to <YYYY-MM-DD>"
                );
            };
            let period = CostManagementQueryTimePeriod::from_dates(start, end)?;
            Ok((CostManagementTimeframeType::Custom, Some(period)))
        }
        other => {
            ensure!(
                from.is_none() && to.is_none(),
                "--from and --to are only valid with --timeframe custom (or omit --timeframe)"
            );
            Ok((other.into(), None))
        }
    }
}
