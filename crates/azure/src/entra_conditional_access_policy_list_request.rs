use crate::MicrosoftGraphHelper;
use arbitrary::Arbitrary;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_azure_types::ConditionalAccessPolicy;
use cloud_terrastodon_cache::CacheKey;
use cloud_terrastodon_cache::HasCacheKey;
use cloud_terrastodon_cache::InvalidatesOwnCacheKey;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::SingleActionSubspace;
use facet::Facet;
use facet::Shape;
use std::path::PathBuf;
use std::sync::Arc;

#[must_use = "This is a future request, you must .execute it"]
#[derive(Arbitrary, Facet)]
pub struct EntraConditionalAccessPolicyListRequest {
    pub authentication: AzureBearerAuthenticationSelection,
}

impl InvalidatesOwnCacheKey for EntraConditionalAccessPolicyListRequest {}

impl HasCacheKey for EntraConditionalAccessPolicyListRequest {
    fn cache_key(&self) -> eyre::Result<CacheKey> {
        CacheKey::from_relative_path(PathBuf::from_iter([
            "ms",
            "graph",
            "GET",
            "conditional_access_policies",
            self.authentication.tenant_id.to_string().as_str(),
        ]))
    }
}

impl Operation for EntraConditionalAccessPolicyListRequest {
    type Subspace = SingleActionSubspace;
    type Error = eyre::Report;
    type Output = Vec<Arc<ConditionalAccessPolicy>>;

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
            let query = MicrosoftGraphHelper::new(
                "https://graph.microsoft.com/beta/identity/conditionalAccess/policies",
                Some(self.cache_key()?),
                self.authentication,
            );

            let policies = query.fetch_all(&executor).await?;
            Ok(policies)
        })
    }
}

cloud_terrastodon_registry::register_thing!(EntraConditionalAccessPolicyListRequest);
cloud_terrastodon_registry::register_arbitrary!(EntraConditionalAccessPolicyListRequest);
cloud_terrastodon_registry::register_operation!(EntraConditionalAccessPolicyListRequest);

cloud_terrastodon_registry_execution::register_runtime_test!(
    EntraConditionalAccessPolicyListRequest,
    name = "conditional-access-policy-list",
    cached
);
