use crate::AzureEligibleChildResourcesAtScopeRequest;
use crate::AzureResourceGroupListRequest;
use crate::FetchChildrenBehaviour;
use arbitrary::Arbitrary;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_azure_types::AsScope;
use cloud_terrastodon_azure_types::EligibleChildResource;
use cloud_terrastodon_azure_types::EligibleChildResourceKind;
use cloud_terrastodon_azure_types::ManagementGroupId;
use cloud_terrastodon_azure_types::Scope;
use cloud_terrastodon_cache::CacheInvalidationKeys;
use cloud_terrastodon_cache::CacheKey;
use cloud_terrastodon_cache::HasCacheKey;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_execution::action_subspace_ref;
use cloud_terrastodon_execution::legacy_request_subspace_ref;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::SingleActionSubspace;
use eyre::Result;
use facet::Facet;
use facet::Shape;
use std::sync::Arc;

#[must_use = "This is a future request, you must .execute it"]
#[derive(Debug, Clone, Arbitrary, Facet)]
#[facet(traits(Clone))]
pub struct AzureEligibleChildResourceListRequest {
    pub authentication: AzureBearerAuthenticationSelection,
}

impl CacheInvalidationKeys for AzureEligibleChildResourceListRequest {
    fn cache_keys_to_invalidate(&self) -> Result<Vec<CacheKey>> {
        // Both inventory reads contribute to this composition.
        Ok(vec![
            AzureEligibleChildResourcesAtScopeRequest {
                scope: ManagementGroupId::from_name(&self.authentication.tenant_id.to_string())
                    .as_scope_impl(),
                behaviour: FetchChildrenBehaviour::GetAllChildren,
                authentication: self.authentication,
            }
            .cache_key()?,
            AzureResourceGroupListRequest {
                authentication: self.authentication,
            }
            .cache_key()?,
        ])
    }
}

impl Operation for AzureEligibleChildResourceListRequest {
    type Subspace = SingleActionSubspace;
    type Error = eyre::Report;
    type Output = Vec<Arc<EligibleChildResource>>;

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
        ActionSubspaceSpec::new(
            &[],
            [
                legacy_request_subspace_ref::<AzureEligibleChildResourcesAtScopeRequest>(),
                action_subspace_ref::<AzureResourceGroupListRequest>(
                    SingleActionSubspace::Default,
                ),
            ],
        )
    }

    fn invoke<'exec>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'exec, Self::Output>
    where
        Self: 'exec,
        Self::Output: 'exec,
    {
        Box::pin(async move {
            let executor = executor.with_authentication_lease(&self.authentication.into())?;
            // Azure defines the tenant root management-group ID as the tenant ID:
            // https://learn.microsoft.com/en-us/azure/governance/management-groups/overview
            let mut resource_containers = AzureEligibleChildResourcesAtScopeRequest {
                scope: ManagementGroupId::from_name(&self.authentication.tenant_id.to_string())
                    .as_scope_impl(),
                behaviour: FetchChildrenBehaviour::GetAllChildren,
                authentication: self.authentication,
            }
            .execute(&executor)
            .await?;
            // this contains management groups and subscriptions

            let rgs = AzureResourceGroupListRequest {
                authentication: self.authentication,
            }
            .execute(&executor)
            .await?
            .into_iter()
            .map(|x| {
                Arc::new(EligibleChildResource {
                    name: x.name.to_string(),
                    kind: EligibleChildResourceKind::ResourceGroup,
                    id: x.as_scope().as_scope_impl(),
                })
            });
            resource_containers.extend(rgs);
            // extend to include resource groups

            Ok(resource_containers)
        })
    }
}

cloud_terrastodon_registry::register_thing!(AzureEligibleChildResourceListRequest);
cloud_terrastodon_registry::register_arbitrary!(AzureEligibleChildResourceListRequest);
cloud_terrastodon_registry::register_operation!(AzureEligibleChildResourceListRequest);

cloud_terrastodon_registry_execution::register_runtime_test!(
    AzureEligibleChildResourceListRequest,
    name = "eligible-child-resource-list",
    cached
);
