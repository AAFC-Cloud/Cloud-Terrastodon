use crate::ResourceGraphHelper;
use arbitrary::Arbitrary;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_azure_types::AzureAppServiceResource;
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
use indoc::indoc;
use std::path::PathBuf;
use std::sync::Arc;
use tracing::debug;

#[must_use = "This is a future request, you must .execute it"]
#[derive(Arbitrary, Debug, Clone, Facet)]
#[facet(traits(Clone))]
pub struct AzureAppServiceListRequest {
    pub authentication: AzureBearerAuthenticationSelection,
}

impl InvalidatesOwnCacheKey for AzureAppServiceListRequest {}

impl HasCacheKey for AzureAppServiceListRequest {
    fn cache_key(&self) -> eyre::Result<CacheKey> {
        CacheKey::from_relative_path(PathBuf::from_iter([
            "az",
            "resource_graph",
            "app_services",
            self.authentication.tenant_id.to_string().as_str(),
        ]))
    }
}

impl Operation for AzureAppServiceListRequest {
    type Subspace = SingleActionSubspace;
    type Error = eyre::Report;
    type Output = Vec<Arc<AzureAppServiceResource>>;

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
            debug!(%self.authentication.tenant_id, "Fetching app services");
            let query = indoc! {r#"
        Resources
        | where type == "microsoft.web/sites"
        | project
            id,
            tenantId,
            name,
            kind,
            location,
            tags,
            properties
        "#}
            .to_owned();

            let app_services =
                ResourceGraphHelper::new(query, Some(self.cache_key()?), self.authentication)
                    .collect_all::<AzureAppServiceResource>(&executor)
                    .await?;
            debug!(count = app_services.len(), "Fetched app services");
            Ok(app_services)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_authentication::test_authentication;
    use cloud_terrastodon_registry::RuntimeValue;
    use eyre::Result;

    #[test]
    fn reflected_app_service_list_clone_retains_its_owned_tenant() -> Result<()> {
        let tenant_id = "11111111-1111-1111-1111-111111111111".parse()?;
        let original = RuntimeValue::from_box(Box::new(AzureAppServiceListRequest {
            authentication: AzureBearerAuthenticationSelection {
                tenant_id,
                ..test_authentication()
            },
        }))?;
        let cloned = original
            .try_clone()?
            .into_box::<AzureAppServiceListRequest>()?
            .downcast::<AzureAppServiceListRequest>()
            .expect("reflected cloning preserves the request type");
        drop(original);
        assert_eq!(cloned.authentication.tenant_id, tenant_id);
        assert_eq!(
            cloned.authentication.account_id,
            test_authentication().account_id
        );
        Ok(())
    }
}

cloud_terrastodon_registry::register_thing!(AzureAppServiceListRequest);
cloud_terrastodon_registry::register_arbitrary!(AzureAppServiceListRequest);
cloud_terrastodon_registry::register_operation!(AzureAppServiceListRequest);

cloud_terrastodon_registry_execution::register_runtime_test!(
    AzureAppServiceListRequest,
    name = "app-service-list",
    cached
);
