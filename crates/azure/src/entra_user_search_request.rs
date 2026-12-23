use crate::MicrosoftGraphHelper;
use arbitrary::Arbitrary;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_azure_types::EntraUser;
use cloud_terrastodon_azure_types::EntraUserId;
use cloud_terrastodon_azure_types::PercentEncodeExt;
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
use eyre::Result;
use facet::Facet;
use facet::Shape;
use std::sync::Arc;
use std::time::Duration;
use tracing::debug;

const USER_SEARCH_CACHE_DURATION: Duration = Duration::from_secs(60);

/// Search Graph v1.0 [users](https://learn.microsoft.com/graph/api/user-list?view=graph-rest-1.0)
/// by object ID, by exact display name, or by a prefix of their identity or name.
#[must_use = "This is a future request, you must .execute it"]
#[derive(Arbitrary, Facet)]
pub struct EntraUserSearchRequest {
    pub search_term: String,
    pub authentication: AzureBearerAuthenticationSelection,
    /// Match a supplied object ID or an exact display name.
    #[facet(default)]
    pub exact_display_name: bool,
}

impl EntraUserSearchRequest {
    /// The invalidation root shared by all search terms in this tenant.
    pub(crate) fn tenant_cache_key(&self) -> Result<CacheKey> {
        Ok(CacheKey {
            scope: CacheScope::try_from_components([
                "ms",
                "graph",
                "GET",
                "users",
                "search",
                &self.authentication.tenant_id.to_string(),
            ])?,
            valid_for: USER_SEARCH_CACHE_DURATION,
        })
    }

    fn url(&self) -> String {
        let search_term = self.search_term.trim();
        let filter = if self.exact_display_name {
            match search_term.parse::<EntraUserId>() {
                Ok(id) => format!("id eq '{id}'"),
                Err(_) => format!("displayName eq '{}'", escape_odata_string(search_term)),
            }
        } else {
            let search_term = escape_odata_string(search_term);
            format!(
                "startswith(displayName,'{search_term}') or startswith(givenName,'{search_term}') or startswith(surname,'{search_term}') or startswith(mail,'{search_term}') or startswith(userPrincipalName,'{search_term}')"
            )
        };

        format!(
            "https://graph.microsoft.com/v1.0/users?$select={}&$filter={}",
            EntraUser::SELECT,
            filter.percent_encode()
        )
    }
}

impl InvalidatesOwnCacheKey for EntraUserSearchRequest {}

impl HasCacheKey for EntraUserSearchRequest {
    fn cache_key(&self) -> eyre::Result<CacheKey> {
        let search_hash = blake3::hash(self.search_term.trim().as_bytes())
            .to_hex()
            .to_string();
        let key = self.tenant_cache_key()?;
        if self.exact_display_name {
            key.join("exact-display-name")?.join(search_hash)
        } else {
            key.join(search_hash)
        }
    }
}

impl Operation for EntraUserSearchRequest {
    type Subspace = SingleActionSubspace;
    type Error = eyre::Report;
    type Output = Vec<Arc<EntraUser>>;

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
            let search_term = self.search_term.trim();
            if search_term.is_empty() {
                debug!(tenant_id = %self.authentication.tenant_id, "Skipping empty Entra user search");
                return Ok(Vec::new());
            }

            debug!(
                tenant_id = %self.authentication.tenant_id,
                search_term,
                "Searching Entra users"
            );
            let users: Vec<Arc<EntraUser>> =
                MicrosoftGraphHelper::new(self.url(), Some(self.cache_key()?), self.authentication)
                    .fetch_all(&executor)
                    .await?;
            debug!(tenant_id = %self.authentication.tenant_id, count = users.len(), "Found Entra users");
            Ok(users)
        })
    }
}

fn escape_odata_string(value: &str) -> String {
    value.replace('\'', "''")
}

cloud_terrastodon_registry::register_thing!(EntraUserSearchRequest);
cloud_terrastodon_registry::register_arbitrary!(EntraUserSearchRequest);
cloud_terrastodon_registry::register_operation!(EntraUserSearchRequest);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_authentication::test_authentication;
    use cloud_terrastodon_command::CancellationToken;

    #[test]
    fn exact_search_escapes_display_names_as_odata_query_values() {
        CancellationToken::new()
            .with_scope(|_cancellation| {
                let authentication = test_authentication();
                let request = EntraUserSearchRequest {
                    exact_display_name: true,
                    search_term: "O'Neil & Smith".to_owned(),
                    authentication,
                };

                assert!(
                    request
                        .url()
                        .contains("displayName%20eq%20%27O%27%27Neil%20%26%20Smith%27")
                );
                eyre::Ok(())
            })
            .expect("uncancelled test scope");
    }

    #[test]
    fn paginated_search_cache_expires() {
        CancellationToken::new()
            .with_scope(|_cancellation| {
                let authentication = test_authentication();
                let request = EntraUserSearchRequest {
                    exact_display_name: false,
                    search_term: "Smith".to_owned(),
                    authentication,
                };

                assert_eq!(request.cache_key()?.valid_for, Duration::from_secs(60));
                eyre::Ok(())
            })
            .expect("uncancelled test scope");
    }
}

cloud_terrastodon_registry_execution::register_runtime_test!(
    EntraUserSearchRequest,
    name = "entra-user-search",
    cached
);
