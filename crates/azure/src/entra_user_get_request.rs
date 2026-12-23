use arbitrary::Arbitrary;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_azure_types::AzureTenantId;
use cloud_terrastodon_azure_types::EntraUser;
use cloud_terrastodon_azure_types::EntraUserArgument;
use cloud_terrastodon_azure_types::PercentEncodeExt;
use cloud_terrastodon_cache::CacheKey;
use cloud_terrastodon_cache::CacheOperationOwner;
use cloud_terrastodon_cache::HasCacheKey;
use cloud_terrastodon_cache::InvalidatesOwnCacheKey;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_pathing::sanitize_windows_path_component;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::SingleActionSubspace;
use cloud_terrastodon_rest::RestRequest;
use eyre::Result;
use facet::Facet;
use facet::Shape;
use http::Method;
use std::path::PathBuf;
use std::sync::Arc;
use tracing::debug;
use url::Url;

/// Fetch a Microsoft Graph v1.0 [user](https://learn.microsoft.com/en-us/graph/api/user-get?view=graph-rest-1.0)
/// by object ID or validated user principal name.
///
/// Guest UPNs are percent-encoded. Leading `$` names use Graph's documented
/// parenthesized key syntax, with embedded apostrophes escaped as OData string
/// literals. An absent user returns a typed [`cloud_terrastodon_rest::RestHttpError`]
/// with status 404; authentication, transport, and decoding failures remain errors.
#[must_use = "This is a future request, you must .execute it"]
#[derive(Facet)]
pub struct EntraUserGetRequest<'a> {
    pub lookup: EntraUserArgument<'a>,
    pub authentication: AzureBearerAuthenticationSelection,
}

impl<'a> Arbitrary<'a> for EntraUserGetRequest<'static> {
    fn arbitrary(u: &mut arbitrary::Unstructured<'a>) -> arbitrary::Result<Self> {
        Ok(Self {
            lookup: Arbitrary::arbitrary(u)?,
            authentication: arbitrary::Arbitrary::arbitrary(u)?,
        })
    }
}

impl EntraUserGetRequest<'_> {
    fn url(&self) -> Result<Url> {
        let mut url = Self::url_for_lookup(&self.lookup)?;
        url.query_pairs_mut()
            .append_pair("$select", EntraUser::SELECT);
        Ok(url)
    }

    pub(crate) fn url_for_lookup(lookup: &EntraUserArgument<'_>) -> Result<Url> {
        let path = match lookup {
            EntraUserArgument::ObjectId(user_id) => format!("users/{user_id}"),
            EntraUserArgument::UserPrincipalName(user_principal_name)
                if user_principal_name.as_str().starts_with('$') =>
            {
                // https://learn.microsoft.com/en-us/graph/api/user-get?view=graph-rest-1.0#http-request
                // Quoted keys follow OData literal escaping before URL encoding:
                // https://learn.microsoft.com/en-us/graph/query-parameters#escaping-single-quotes
                format!(
                    "users('{}')",
                    user_principal_name
                        .as_str()
                        .replace('\'', "''")
                        .percent_encode()
                )
            }
            EntraUserArgument::UserPrincipalName(user_principal_name) => {
                format!("users/{}", user_principal_name.as_str().percent_encode())
            }
        };
        Ok(Url::parse(&format!(
            "https://graph.microsoft.com/v1.0/{path}"
        ))?)
    }

    pub(crate) fn lookup_cache_key(
        lookup: &EntraUserArgument<'_>,
        tenant_id: AzureTenantId,
    ) -> Result<CacheKey> {
        let tenant_id = tenant_id.to_string();

        match lookup {
            EntraUserArgument::ObjectId(user_id) => {
                let user_id = user_id.to_string();
                CacheKey::from_relative_path(PathBuf::from_iter([
                    "ms",
                    "graph",
                    "GET",
                    "users",
                    tenant_id.as_str(),
                    user_id.as_str(),
                ]))
            }
            EntraUserArgument::UserPrincipalName(user_principal_name) => {
                let user_principal_name_component =
                    sanitize_windows_path_component(user_principal_name.as_str());
                // The spelling fingerprint keeps distinct requests separate even
                // on a case-insensitive filesystem; the identity remains readable.
                let user_principal_name_hash =
                    blake3::hash(user_principal_name.as_str().as_bytes())
                        .to_hex()
                        .to_string();
                CacheKey::from_relative_path(PathBuf::from_iter([
                    "ms",
                    "graph",
                    "GET",
                    "users",
                    "by_user_principal_name",
                    tenant_id.as_str(),
                    user_principal_name_component.as_str(),
                    user_principal_name_hash.as_str(),
                ]))
            }
        }
    }
}

impl InvalidatesOwnCacheKey for EntraUserGetRequest<'_> {}

impl HasCacheKey for EntraUserGetRequest<'_> {
    fn cache_key(&self) -> Result<CacheKey> {
        Self::lookup_cache_key(&self.lookup, self.authentication.tenant_id)
    }
}

impl Operation for EntraUserGetRequest<'_> {
    type Subspace = SingleActionSubspace;
    type Error = eyre::Report;
    type Output = Arc<EntraUser>;

    const OPERATION_SHAPE: &'static Shape = <Self as Facet<'_>>::SHAPE;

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
            match &self.lookup {
                EntraUserArgument::ObjectId(user_id) => {
                    debug!(
                        tenant_id = %self.authentication.tenant_id,
                        user_id = %user_id,
                        "Fetching user by object id"
                    );
                }
                EntraUserArgument::UserPrincipalName(user_principal_name) => {
                    debug!(
                        tenant_id = %self.authentication.tenant_id,
                        user_principal_name = %user_principal_name,
                        "Fetching Entra user by user principal name"
                    );
                }
            }

            let mut request = RestRequest::from_method_and_url(Method::GET, self.url()?)?
                .authentication(self.authentication.into());
            request.cache_key = Some(self.cache_key()?);
            request
                .receive_cached::<EntraUser>(
                    &executor,
                    CacheOperationOwner::of::<EntraUserGetRequest<'static>>(),
                )
                .await
        })
    }
}

cloud_terrastodon_registry::register_thing!(EntraUserGetRequest<'static>);
cloud_terrastodon_registry::register_arbitrary!(EntraUserGetRequest<'static>);
cloud_terrastodon_registry::register_operation!(EntraUserGetRequest<'static>);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_authentication::test_authentication;
    use cloud_terrastodon_command::CancellationToken;
    use std::borrow::Cow;

    #[test]
    fn url_keeps_special_upns_in_the_user_key() {
        CancellationToken::new()
            .with_scope(|_cancellation| {
                let authentication = test_authentication();
                for (upn, expected_path) in [
                    ("O'Neil@example.com", "/v1.0/users/O%27Neil%40example.com"),
                    (
                        "$O'Neil#EXT#@example.com",
                        "/v1.0/users('%24O%27%27Neil%23EXT%23%40example.com')",
                    ),
                    (
                        "guest_example.com#EXT#@tenant.example",
                        "/v1.0/users/guest_example.com%23EXT%23%40tenant.example",
                    ),
                    (
                        "person+tag/alias?x&y%z@example.com",
                        "/v1.0/users/person%2Btag%2Falias%3Fx%26y%25z%40example.com",
                    ),
                ] {
                    let request = EntraUserGetRequest {
                        lookup: upn.parse()?,
                        authentication,
                    };
                    let url = request.url()?;
                    assert_eq!(url.path(), expected_path);
                    assert!(url.fragment().is_none());
                    assert_eq!(
                        url.query_pairs().collect::<Vec<_>>(),
                        vec![(Cow::Borrowed("$select"), Cow::Borrowed(EntraUser::SELECT))]
                    );
                }
                eyre::Ok(())
            })
            .expect("uncancelled test scope");
    }
}

cloud_terrastodon_registry_execution::register_runtime_test!(
    EntraUserGetRequest<'static>,
    name = "entra-user-get",
    cached
);
