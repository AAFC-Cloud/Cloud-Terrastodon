use crate::MicrosoftGraphHelper;
use arbitrary::Arbitrary;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_azure_types::EntraDirectoryObjectUser;
use cloud_terrastodon_azure_types::EntraUserAddressCandidate;
use cloud_terrastodon_azure_types::UserPrincipalName;
use cloud_terrastodon_cache::CacheKey;
use cloud_terrastodon_cache::CacheScope;
use cloud_terrastodon_cache::HasCacheKey;
use cloud_terrastodon_cache::InvalidatesOwnCacheKey;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::SingleActionSubspace;
use eyre::Report;
use eyre::Result;
use facet::Facet;
use facet::Shape;
use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;
use url::Url;

/// Find all users matching an exact email address or sign-in name.
///
/// Searches mail, UPN, alternative mail, and SMTP proxy addresses in the
/// [Microsoft Graph users collection](https://learn.microsoft.com/en-us/graph/api/user-list?view=graph-rest-1.0)
/// using the [B2B invitation lookup guidance](https://learn.microsoft.com/en-us/entra/external-id/customize-invitation-api#determine-if-a-user-was-already-invited-to-your-directory).
/// This also recognizes the
/// [B2B invitation UPN format](https://learn.microsoft.com/en-us/entra/external-id/user-properties#user-principal-name),
/// even when the guest's mail address differs. Preserve all distinct matches
/// because a mail address may be recorded on more than one account.
#[derive(Debug, Clone, Arbitrary, Facet)]
#[facet(traits(Clone))]
pub struct EntraUserAddressLookupRequest {
    pub authentication: AzureBearerAuthenticationSelection,
    /// Accepts a mail address or UPN in the same local-part@domain syntax.
    pub address: UserPrincipalName,
}

impl HasCacheKey for EntraUserAddressLookupRequest {
    fn cache_key(&self) -> Result<CacheKey> {
        let address_hash = blake3::hash(self.address.comparison_key().as_bytes()).to_hex();
        Ok(CacheKey {
            scope: CacheScope::try_from_components([
                "ms",
                "graph",
                "v1.0",
                "tenants",
                &self.authentication.tenant_id.to_string(),
                "users",
                "address-and-aliases",
                address_hash.as_str(),
            ])?,
            valid_for: Duration::from_secs(60),
        })
    }
}

impl InvalidatesOwnCacheKey for EntraUserAddressLookupRequest {}

impl Operation for EntraUserAddressLookupRequest {
    type Subspace = SingleActionSubspace;
    type Error = Report;
    type Output = Vec<Arc<EntraDirectoryObjectUser>>;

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
        ActionSubspaceSpec::leaf(&[Effect::Read])
    }

    fn invoke<'exec>(
        self,
        executor: CloudTerrastodonExecutor,
    ) -> ExecutionFuture<'exec, Self::Output>
    where
        Self: 'exec,
        Self::Output: 'exec,
    {
        Box::pin(async move {
            let executor = executor.with_authentication_lease(&self.authentication.into())?;
            let mut url = Url::parse("https://graph.microsoft.com/v1.0/users")?;
            let address = self.address.as_str().replace('\'', "''");
            let guest_upn = address.replace('@', "_");
            url.query_pairs_mut()
                .append_pair(
                    "$select",
                    "id,displayName,mail,userPrincipalName,otherMails,proxyAddresses",
                )
                // These predicates use the default query operators supported by the
                // Graph user index. Only search the specific invited-address prefix.
                // https://learn.microsoft.com/en-us/graph/aad-advanced-queries#user-properties
                .append_pair(
                    "$filter",
                    &format!(
                        "mail eq '{address}' or userPrincipalName eq '{address}' \
                         or otherMails/any(a:a eq '{address}') \
                         or proxyAddresses/any(a:a eq 'SMTP:{address}') \
                         or proxyAddresses/any(a:a eq 'smtp:{address}') \
                         or startsWith(userPrincipalName,'{guest_upn}#EXT#@')",
                    ),
                );
            let candidates: Vec<Arc<EntraUserAddressCandidate>> =
                MicrosoftGraphHelper::new(url, Some(self.cache_key()?), self.authentication)
                    .fetch_all(&executor)
                    .await?;
            executor.cancellation().bail_if_cancelled()?;

            let mut seen = HashSet::new();
            Ok(candidates
                .into_iter()
                .filter(|candidate| {
                    candidate.matches_address(&self.address) && seen.insert(candidate.user.id)
                })
                .map(|candidate| Arc::new(candidate.user.clone()))
                .collect())
        })
    }
}

cloud_terrastodon_registry::register_thing!(EntraUserAddressLookupRequest);
cloud_terrastodon_registry::register_arbitrary!(EntraUserAddressLookupRequest);
cloud_terrastodon_registry::register_operation!(EntraUserAddressLookupRequest);
