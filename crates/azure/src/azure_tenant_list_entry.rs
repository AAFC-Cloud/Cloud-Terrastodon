use crate::get_tracked_tenant;
use crate::list_tracked_tenant_aliases;
use crate::list_tracked_tenant_aliases_for;
use cloud_terrastodon_auth::CloudTerrastodonAccountDefault;
use cloud_terrastodon_auth::CloudTerrastodonAccountStore;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountId;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountNamespace;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountScope;
use cloud_terrastodon_azure_types::AzureTenantAlias;
use cloud_terrastodon_azure_types::AzureTenantId;
use cloud_terrastodon_command::CancellationScope;
use eyre::Result;
use facet::Facet;
use std::collections::HashMap;

/// A tracked Azure tenant's local aliases and explicitly configured account default.
#[derive(Debug, Clone, Facet)]
pub struct AzureTenantListEntry {
    pub tenant_id: AzureTenantId,
    pub aliases: Vec<AzureTenantAlias>,
    /// The ID of the default account in this tenant, when configured and visible.
    pub default_account: Option<CloudTerrastodonAccountId>,
}

impl AzureTenantListEntry {
    /// Read local tenant configuration. A scoped invocation can see only its own tenant.
    pub async fn list(
        cancellation: &CancellationScope,
        account_scope: Option<&CloudTerrastodonAccountScope>,
    ) -> Result<Vec<Self>> {
        let tenants = match account_scope {
            Some(scope) => {
                let Some(tenant) = scope.tenant_id() else {
                    return Ok(Vec::new());
                };
                // Even without tracking, demo mode exposes the selected account's directory.
                let aliases = if get_tracked_tenant(tenant).await?.is_some() {
                    let mut aliases = list_tracked_tenant_aliases_for(tenant).await?;
                    aliases.sort_unstable();
                    aliases.dedup();
                    aliases
                } else {
                    Vec::new()
                };
                HashMap::from([(tenant, aliases)])
            }
            None => list_tracked_tenant_aliases().await?,
        };
        cancellation.bail_if_cancelled()?;
        let store = CloudTerrastodonAccountStore::configured();
        let catalogue = match account_scope {
            Some(scope) => store.load_for_account(scope.account_id())?,
            None => store.load()?,
        };
        Ok(Self::with_defaults(tenants, catalogue.defaults))
    }

    fn with_defaults(
        tenants: HashMap<AzureTenantId, Vec<AzureTenantAlias>>,
        defaults: Vec<CloudTerrastodonAccountDefault>,
    ) -> Vec<Self> {
        let defaults: HashMap<_, _> = defaults
            .into_iter()
            .filter_map(|default| match default.namespace {
                CloudTerrastodonAccountNamespace::Entra { tenant_id } => {
                    Some((tenant_id, default.account_id))
                }
                _ => None,
            })
            .collect();
        let mut rows: Vec<_> = tenants
            .into_iter()
            .map(|(tenant_id, aliases)| Self {
                tenant_id,
                aliases,
                default_account: defaults.get(&tenant_id).copied(),
            })
            .collect();
        rows.sort_unstable_by_key(|tenant| tenant.tenant_id);
        rows
    }
}

cloud_terrastodon_registry::register_thing!(AzureTenantListEntry);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joins_defaults_to_tracked_tenants_and_keeps_aliases() -> Result<()> {
        let first: AzureTenantId = "10000000-0000-4000-8000-000000000001".parse()?;
        let second: AzureTenantId = "10000000-0000-4000-8000-000000000002".parse()?;
        let forgotten: AzureTenantId = "10000000-0000-4000-8000-000000000003".parse()?;
        let account: CloudTerrastodonAccountId = "20000000-0000-4000-8000-000000000001".parse()?;
        let alias: AzureTenantAlias = "work".parse()?;

        let rows = AzureTenantListEntry::with_defaults(
            HashMap::from([(second, vec![alias.clone()]), (first, Vec::new())]),
            vec![
                CloudTerrastodonAccountDefault {
                    namespace: CloudTerrastodonAccountNamespace::Entra { tenant_id: second },
                    account_id: account,
                },
                CloudTerrastodonAccountDefault {
                    namespace: CloudTerrastodonAccountNamespace::Entra {
                        tenant_id: forgotten,
                    },
                    account_id: "20000000-0000-4000-8000-000000000002".parse()?,
                },
            ],
        );
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].tenant_id, first);
        assert_eq!(rows[0].default_account, None);
        assert_eq!(rows[1].tenant_id, second);
        assert_eq!(rows[1].aliases, [alias]);
        assert_eq!(rows[1].default_account, Some(account));
        Ok(())
    }
}
