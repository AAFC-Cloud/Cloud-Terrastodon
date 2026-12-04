use crate::capture_gui_failure::capture_gui_failure;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountScope;
use cloud_terrastodon_azure::AzureTenantAlias;
use cloud_terrastodon_azure::AzureTenantId;
use cloud_terrastodon_azure::get_default_tenant_id;
use cloud_terrastodon_azure::get_tracked_tenant;
use cloud_terrastodon_azure::list_tracked_tenant_aliases;
use cloud_terrastodon_azure::list_tracked_tenant_aliases_for;
use std::io::Error;
use std::io::ErrorKind;
use teamy_cancellation::CancellationScope;
use teamy_tracing::DiagnosticReport;

/// Local tenant metadata displayed by the tenant manager.
pub(crate) struct AzureTrackedTenantCatalogue {
    pub tenants: Vec<(AzureTenantId, Vec<AzureTenantAlias>)>,
    pub default: Result<Option<AzureTenantId>, DiagnosticReport>,
}

impl AzureTrackedTenantCatalogue {
    pub async fn load(
        cancellation: &CancellationScope,
        account_scope: Option<&CloudTerrastodonAccountScope>,
    ) -> eyre::Result<Self> {
        if let Some(account_scope) = account_scope {
            let Some(tenant) = account_scope.tenant_id() else {
                return Ok(Self {
                    tenants: Vec::new(),
                    default: Ok(None),
                });
            };
            let aliases = if get_tracked_tenant(tenant).await?.is_some() {
                list_tracked_tenant_aliases_for(tenant).await?
            } else {
                Vec::new()
            };
            // Expose the account's directory even if it has no saved aliases.
            return Ok(Self {
                tenants: vec![(tenant, aliases)],
                default: Ok(get_default_tenant_id(cancellation)
                    .await
                    .ok()
                    .filter(|default| *default == tenant)),
            });
        }
        let mut tenants: Vec<_> = list_tracked_tenant_aliases().await?.into_iter().collect();
        tenants.sort_by_key(|(tenant, _)| *tenant);
        cancellation.bail_if_cancelled()?;
        let default = match get_default_tenant_id(cancellation).await {
            Ok(tenant) => Ok(Some(tenant)),
            Err(error)
                if error
                    .downcast_ref::<Error>()
                    .is_some_and(|source| source.kind() == ErrorKind::NotFound) =>
            {
                Ok(None)
            }
            // A bad default is recoverable by choosing another tenant.
            Err(error) => Err(capture_gui_failure(
                error,
                "Could not load the default tenant",
            )),
        };
        Ok(Self { tenants, default })
    }
}
