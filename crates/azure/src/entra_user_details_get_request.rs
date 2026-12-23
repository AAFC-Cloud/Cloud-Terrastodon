use crate::EntraUserGetRequest;
use arbitrary::Arbitrary;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_azure_types::EntraUser;
use cloud_terrastodon_azure_types::EntraUserArgument;
use cloud_terrastodon_azure_types::EntraUserDetails;
use cloud_terrastodon_cache::CacheKey;
use cloud_terrastodon_cache::CacheOperationOwner;
use cloud_terrastodon_cache::HasCacheKey;
use cloud_terrastodon_cache::InvalidatesOwnCacheKey;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::SingleActionSubspace;
use cloud_terrastodon_rest::RestRequest;
use eyre::Result;
use facet::Facet;
use facet::Shape;
use http::Method;
use std::sync::Arc;

/// Inspect additional directory attributes for one [Microsoft Graph v1.0 user](https://learn.microsoft.com/en-us/graph/api/user-get?view=graph-rest-1.0).
///
/// Graph requires an explicit `$select` for properties outside the standard
/// response. This projection covers directory and identity attributes. It
/// excludes other endpoints and fields with specialized permissions, such as
/// mailbox settings, audit sign-in activity, and custom security attributes.
#[must_use = "This is a future request, you must .execute it"]
#[derive(Facet)]
pub struct EntraUserDetailsGetRequest<'a> {
    pub lookup: EntraUserArgument<'a>,
    pub authentication: AzureBearerAuthenticationSelection,
}

impl<'a> Arbitrary<'a> for EntraUserDetailsGetRequest<'static> {
    fn arbitrary(u: &mut arbitrary::Unstructured<'a>) -> arbitrary::Result<Self> {
        Ok(Self {
            lookup: Arbitrary::arbitrary(u)?,
            authentication: Arbitrary::arbitrary(u)?,
        })
    }
}

impl HasCacheKey for EntraUserDetailsGetRequest<'_> {
    fn cache_key(&self) -> Result<CacheKey> {
        EntraUserGetRequest::lookup_cache_key(&self.lookup, self.authentication.tenant_id)?
            .join("deep")
    }
}

impl InvalidatesOwnCacheKey for EntraUserDetailsGetRequest<'_> {}

impl Operation for EntraUserDetailsGetRequest<'_> {
    type Subspace = SingleActionSubspace;
    type Error = eyre::Report;
    type Output = Arc<EntraUserDetails>;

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
            let mut url = EntraUserGetRequest::url_for_lookup(&self.lookup)?;
            url.query_pairs_mut().append_pair(
                "$select",
                &format!(
                    "{},{}",
                    EntraUser::SELECT,
                    EntraUserDetails::ADDITIONAL_SELECT
                ),
            );
            RestRequest::from_method_and_url(Method::GET, url)?
                .authentication(self.authentication.into())
                .cache(self.cache_key()?)
                .receive_cached(
                    &executor,
                    CacheOperationOwner::of::<EntraUserDetailsGetRequest<'static>>(),
                )
                .await
        })
    }
}

cloud_terrastodon_registry::register_thing!(EntraUserDetailsGetRequest<'static>);
cloud_terrastodon_registry::register_arbitrary!(EntraUserDetailsGetRequest<'static>);
cloud_terrastodon_registry::register_operation!(EntraUserDetailsGetRequest<'static>);
