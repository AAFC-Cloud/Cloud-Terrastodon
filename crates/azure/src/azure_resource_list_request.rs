// $x = az rest --method GET --url 'https://management.azure.com/subscriptions/{subscription_id}/providers?api-version=2021-04-01&' | ConvertFrom-Json
// $x.value | % { $n = $_.namespace; $_.resourceTypes | % { "$n/$($_.resourceType)" } } | fzf
use crate::ResourceGraphHelper;
use arbitrary::Arbitrary;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_azure_types::Resource;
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
use tracing::debug;

#[must_use = "This is a future request, you must .execute it"]
#[derive(Arbitrary, Facet)]
pub struct AzureResourceListRequest {
    pub authentication: AzureBearerAuthenticationSelection,
}

impl InvalidatesOwnCacheKey for AzureResourceListRequest {}

impl HasCacheKey for AzureResourceListRequest {
    fn cache_key(&self) -> eyre::Result<CacheKey> {
        CacheKey::from_relative_path(PathBuf::from_iter([
            "az",
            "resource_graph",
            "resources",
            self.authentication.tenant_id.to_string().as_str(),
        ]))
    }
}

impl Operation for AzureResourceListRequest {
    type Subspace = SingleActionSubspace;
    type Error = eyre::Report;
    type Output = Vec<Arc<Resource>>;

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
            debug!(fetching = "resources");
            let helper = ResourceGraphHelper::new(
                r#"
resources 
| union resourcecontainers
| project
    id,
    ['kind'] = type,
    name,
    location = iff(isempty(location), dynamic(null), todynamic(location)),
    tags,
    properties
"#,
                Some(self.cache_key()?),
                self.authentication,
            );
            let mut helper = helper;
            let resources = helper.collect_all(&executor).await?;
            debug!(count = resources.len(), "Retrieved resources");
            Ok(resources)
        })
    }
}

cloud_terrastodon_registry::register_thing!(AzureResourceListRequest);
cloud_terrastodon_registry::register_arbitrary!(AzureResourceListRequest);
cloud_terrastodon_registry::register_operation!(AzureResourceListRequest);

cloud_terrastodon_registry_execution::register_runtime_test!(
    AzureResourceListRequest,
    name = "resource-list",
    cached
);
