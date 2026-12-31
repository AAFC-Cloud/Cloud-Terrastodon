use crate::FavoriteFormat;
use crate::NavigationAddress;
use crate::PortalLocation;
use crate::PortalTenantHint;
use cloud_terrastodon_auth_cli::AzureAuthenticationArgs;
use cloud_terrastodon_auth_cli::AzureDevOpsAuthenticationArgs;
use cloud_terrastodon_auth_types::AuthSource;
use cloud_terrastodon_auth_types::AzureDevOpsAuthSelection;
use cloud_terrastodon_azure_devops_cli::organization::AzureDevOpsOrganizationListArgs;
use cloud_terrastodon_azure_devops_cli::project::list::AzureDevOpsProjectListArgs;
use cloud_terrastodon_azure_devops_types::AzureDevOpsProjectArgument;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;

pub(crate) fn has_scope(args: &AzureDevOpsAuthenticationArgs) -> bool {
    args.account.is_some() || args.tenant.is_some() || !matches!(args.auth_source, AuthSource::Auto)
}

/// The saved address remains unchanged. Resolve credentials only after the
/// user explicitly requests a scoped conversion or a typed read.
pub(crate) async fn resolve(
    executor: &CloudTerrastodonExecutor,
    address: &NavigationAddress,
    args: AzureDevOpsAuthenticationArgs,
    refresh: bool,
) -> Result<NavigationAddress> {
    let tenant = if let Some(org) = address.organization() {
        let tracked = AzureDevOpsOrganizationListArgs::default()
            .execute(executor)
            .await?;
        let found = tracked.iter().find(|tracked| &tracked.url == org);
        ensure!(
            org.collection_name().is_none() || found.is_some(),
            "Track the DevOps Server collection before resolving its locations"
        );
        found.and_then(|org| org.tenant_id)
    } else {
        None
    };
    let scope = if let Some(scope) = address.authentication() {
        ensure!(
            !has_scope(&args),
            "Edit the pinned address to change its account"
        );
        let effective = if let Some(org) = address.organization() {
            AzureDevOpsAuthenticationArgs::from(scope)
                .resolve(org, executor)
                .await?
        } else {
            let AzureDevOpsAuthSelection::Bearer(account) = scope else {
                return Err(eyre!("A tenant-bound account is required"));
            };
            AzureAuthenticationArgs::from(account)
                .resolve(executor)
                .await?
                .into()
        };
        ensure!(
            scope == effective,
            "The saved account or authentication source is unavailable"
        );
        scope
    } else {
        ensure!(
            args.account.is_some(),
            "A portable address requires an explicit --account"
        );
        if let Some(org) = address.organization() {
            args.resolve(org, executor).await?
        } else {
            if matches!(
                address,
                NavigationAddress::Portal(PortalLocation::ResourceGroup {
                    tenant: Some(PortalTenantHint::Domain(_)),
                    ..
                })
            ) {
                ensure!(
                    args.tenant.is_some(),
                    "Confirm the domain's tenant using --tenant"
                );
            }
            AzureAuthenticationArgs {
                account: args.account,
                tenant: args.tenant,
                auth_source: args.auth_source,
            }
            .resolve(executor)
            .await?
            .into()
        }
    };
    if let AzureDevOpsAuthSelection::Bearer(bearer) = scope {
        ensure!(
            tenant.is_none_or(|id| id == bearer.tenant_id),
            "The selected account belongs to another tenant"
        );
    }
    let id = if let NavigationAddress::Portal(PortalLocation::WorkItem {
        organization,
        project,
        ..
    }) = address
        && matches!(project, AzureDevOpsProjectArgument::Name(_))
    {
        let projects = AzureDevOpsProjectListArgs {
            organization: organization.clone(),
            authentication: scope.into(),
            no_cache: refresh,
        }
        .execute(executor)
        .await?;
        Some(
            project
                .matching_id(projects.iter().map(AsRef::as_ref))?
                .ok_or_else(|| eyre!("Project not found in this organization"))?,
        )
    } else {
        None
    };
    address.with_scope(scope, id)
}

pub(crate) async fn convert(
    executor: &CloudTerrastodonExecutor,
    address: NavigationAddress,
    format: Option<FavoriteFormat>,
    args: AzureDevOpsAuthenticationArgs,
) -> Result<NavigationAddress> {
    let current = FavoriteFormat::of(&address);
    if current == FavoriteFormat::PortalUrl && format == Some(FavoriteFormat::Cli) {
        return resolve(executor, &address, args, false).await;
    }
    ensure!(
        !has_scope(&args),
        "Supply credentials only to convert a portable address to CLI"
    );
    if format == Some(FavoriteFormat::PortalUrl) {
        return Ok(NavigationAddress::Portal(
            address
                .portable()
                .ok_or_else(|| eyre!("This view has no equivalent portal URL"))?,
        ));
    }
    Ok(address)
}
