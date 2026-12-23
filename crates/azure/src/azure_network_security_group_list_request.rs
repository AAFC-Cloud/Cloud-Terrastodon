use crate::ResourceGraphHelper;
use arbitrary::Arbitrary;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_azure_types::AzureNetworkSecurityGroup;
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
use eyre::Result;
use facet::Facet;
use facet::Shape;
use indoc::indoc;
use std::path::PathBuf;
use std::sync::Arc;

/// Inventory network security groups and their typed properties from
/// [Azure Resource Graph](https://learn.microsoft.com/en-us/azure/networking/fundamentals/resource-graph-samples).
#[must_use = "Execute this request with an executor"]
#[derive(Arbitrary, Debug, Facet)]
pub struct AzureNetworkSecurityGroupListRequest {
    pub authentication: AzureBearerAuthenticationSelection,
}

impl HasCacheKey for AzureNetworkSecurityGroupListRequest {
    fn cache_key(&self) -> Result<CacheKey> {
        CacheKey::from_relative_path(
            PathBuf::from("az/resource_graph/network_security_groups")
                .join(self.authentication.tenant_id.to_string()),
        )
    }
}

impl InvalidatesOwnCacheKey for AzureNetworkSecurityGroupListRequest {}

impl Operation for AzureNetworkSecurityGroupListRequest {
    type Subspace = SingleActionSubspace;
    type Error = eyre::Report;
    type Output = Vec<Arc<AzureNetworkSecurityGroup>>;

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
            ResourceGraphHelper::new(
                indoc! {r#"
                    Resources
                    | where type =~ "microsoft.network/networksecuritygroups"
                    | project id, name, location, type, tags, properties
                "#},
                Some(self.cache_key()?),
                self.authentication,
            )
            .collect_all::<AzureNetworkSecurityGroup>(&executor)
            .await
        })
    }
}

cloud_terrastodon_registry::register_thing!(AzureNetworkSecurityGroupListRequest);
cloud_terrastodon_registry::register_arbitrary!(AzureNetworkSecurityGroupListRequest);
cloud_terrastodon_registry::register_operation!(AzureNetworkSecurityGroupListRequest);
cloud_terrastodon_registry_execution::register_runtime_test!(
    AzureNetworkSecurityGroupListRequest,
    name = "network-security-group-list",
    cached
);
