use crate::AzureAuthenticationArgs;
use cloud_terrastodon_auth::CloudTerrastodonAccountCatalogue;
use cloud_terrastodon_auth::CloudTerrastodonAccountStore;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountArgument;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountNamespace;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountProfile;
use cloud_terrastodon_azure::AzureTenantAliasExt;
use cloud_terrastodon_azure::AzureTenantArgument;
use cloud_terrastodon_azure::AzureTenantId;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;

/// Resolve an optional local `--tenant` filter without falling back to an ambient default tenant.
///
/// Honors demo-mode account scoping and checks provider-supplied local tenant aliases before
/// reading the device's tracked tenant store.
pub async fn resolve_local_tenant_filter(
    tenant: Option<&AzureTenantArgument<'_>>,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<AzureTenantId>> {
    let Some(tenant) = tenant else {
        return Ok(None);
    };
    if executor.account_scope().is_some() {
        let owned = Some(tenant.clone());
        return AzureAuthenticationArgs::resolve_tenant_argument(&owned, executor)
            .await
            .map(Some);
    }
    let tenant_id = match tenant {
        AzureTenantArgument::Id(id) => *id.as_ref(),
        AzureTenantArgument::Alias(alias) => {
            if let Some(resolved) = executor.resolve_local_tenant_alias(alias)? {
                resolved
            } else {
                AzureTenantAliasExt::resolve(alias.as_ref(), executor.cancellation()).await?
            }
        }
    };
    Ok(Some(tenant_id))
}

/// Load the configured account catalogue visible to `executor` (respecting demo mode).
pub fn load_visible_account_catalogue(
    executor: &CloudTerrastodonExecutor,
) -> Result<CloudTerrastodonAccountCatalogue> {
    let store = CloudTerrastodonAccountStore::configured();
    match executor.account_scope() {
        Some(scope) => store.load_for_account(scope.account_id()),
        None => store.load(),
    }
}

/// Resolve an explicit `--account` filter inside `catalogue`, using an optional
/// resolved `tenant_id` to disambiguate shared Entra aliases.
pub fn resolve_account_in_catalogue(
    catalogue: &CloudTerrastodonAccountCatalogue,
    account: &CloudTerrastodonAccountArgument,
    tenant_id: Option<AzureTenantId>,
) -> Result<CloudTerrastodonAccountProfile> {
    let namespace = tenant_id.map(|tenant_id| CloudTerrastodonAccountNamespace::Entra { tenant_id });
    catalogue
        .resolve(Some(account), namespace.as_ref())
        .cloned()
}

/// Resolve an explicit `--account` filter against the visible local account store,
/// using an optional `--tenant` filter to disambiguate shared Entra aliases.
pub async fn resolve_local_account_filter(
    account: &CloudTerrastodonAccountArgument,
    tenant: Option<&AzureTenantArgument<'_>>,
    executor: &CloudTerrastodonExecutor,
) -> Result<CloudTerrastodonAccountProfile> {
    let tenant_id = resolve_local_tenant_filter(tenant, executor).await?;
    let catalogue = load_visible_account_catalogue(executor)?;
    resolve_account_in_catalogue(&catalogue, account, tenant_id)
}

/// Check whether an account profile matches a `--account` filter selector.
pub fn profile_matches_account_filter(
    profile: &CloudTerrastodonAccountProfile,
    account: &CloudTerrastodonAccountArgument,
) -> bool {
    match account {
        CloudTerrastodonAccountArgument::Id(id) => profile.id == *id,
        CloudTerrastodonAccountArgument::Alias(alias) => profile.alias == *alias,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_auth_types::CloudTerrastodonAccountCredential;
    use cloud_terrastodon_auth_types::CloudTerrastodonAccountId;
    use cloud_terrastodon_auth_types::CloudTerrastodonAccountScope;
    use cloud_terrastodon_cache::WorkCache;
    use cloud_terrastodon_execution::AnonymousAuthenticationProvider;
    use std::sync::Arc;
    use teamy_cancellation::CancellationToken;

    #[test]
    fn resolve_account_in_catalogue_disambiguates_shared_aliases_by_tenant() -> Result<()> {
        let first_tenant: AzureTenantId = "10000000-0000-4000-8000-000000000001".parse()?;
        let second_tenant: AzureTenantId = "10000000-0000-4000-8000-000000000002".parse()?;
        let first_id: CloudTerrastodonAccountId = "20000000-0000-4000-8000-000000000001".parse()?;
        let second_id: CloudTerrastodonAccountId =
            "20000000-0000-4000-8000-000000000002".parse()?;
        let catalogue = CloudTerrastodonAccountCatalogue {
            accounts: vec![
                CloudTerrastodonAccountProfile::new(
                    first_id,
                    "shared".parse()?,
                    CloudTerrastodonAccountCredential::AzureCli {
                        tenant_id: first_tenant,
                    },
                ),
                CloudTerrastodonAccountProfile::new(
                    second_id,
                    "shared".parse()?,
                    CloudTerrastodonAccountCredential::AzureCli {
                        tenant_id: second_tenant,
                    },
                ),
            ],
            ..Default::default()
        };

        let selector: CloudTerrastodonAccountArgument = "shared".parse()?;
        assert!(resolve_account_in_catalogue(&catalogue, &selector, None).is_err());
        let resolved =
            resolve_account_in_catalogue(&catalogue, &selector, Some(second_tenant))?;
        assert_eq!(resolved.id, second_id);
        Ok(())
    }

    #[tokio::test]
    async fn resolve_local_tenant_filter_returns_none_when_omitted_and_respects_demo_scope()
    -> Result<()> {
        let first_tenant: AzureTenantId = "10000000-0000-4000-8000-000000000001".parse()?;
        let other_tenant: AzureTenantId = "10000000-0000-4000-8000-000000000002".parse()?;
        let profile = CloudTerrastodonAccountProfile::new(
            "20000000-0000-4000-8000-000000000001".parse()?,
            "scoped".parse()?,
            CloudTerrastodonAccountCredential::AzureCli {
                tenant_id: first_tenant,
            },
        );
        let account_scope = CloudTerrastodonAccountScope::from(&profile);

        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                )
                .with_account_scope(account_scope);

                assert_eq!(resolve_local_tenant_filter(None, &executor).await?, None);
                let matching = AzureTenantArgument::from(first_tenant);
                assert_eq!(
                    resolve_local_tenant_filter(Some(&matching), &executor).await?,
                    Some(first_tenant)
                );
                let mismatched = AzureTenantArgument::from(other_tenant);
                assert!(
                    resolve_local_tenant_filter(Some(&mismatched), &executor)
                        .await
                        .is_err()
                );
                eyre::Ok(())
            })
            .await
    }
}
