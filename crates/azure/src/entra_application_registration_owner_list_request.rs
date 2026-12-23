use crate::MicrosoftGraphHelper;
use arbitrary::Arbitrary;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_azure_types::EntraApplicationObjectId;
use cloud_terrastodon_azure_types::EntraDirectoryObject;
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

/// List the direct [owners of an application registration](https://learn.microsoft.com/en-us/graph/api/application-list-owners?view=graph-rest-1.0)
/// through Microsoft Graph v1.0. Follows every page and retains identities
/// when Graph returns limited information about an owner.
#[must_use = "This is a future request, you must .execute it"]
#[derive(Arbitrary, Facet)]
pub struct EntraApplicationRegistrationOwnerListRequest {
    pub authentication: AzureBearerAuthenticationSelection,
    pub application_object_id: EntraApplicationObjectId,
}

impl InvalidatesOwnCacheKey for EntraApplicationRegistrationOwnerListRequest {}

impl HasCacheKey for EntraApplicationRegistrationOwnerListRequest {
    fn cache_key(&self) -> eyre::Result<CacheKey> {
        CacheKey::from_relative_path(PathBuf::from_iter([
            "ms",
            "graph",
            "v1.0",
            "GET",
            "tenants",
            self.authentication.tenant_id.to_string().as_str(),
            "applications",
            self.application_object_id.to_string().as_str(),
            "owners",
        ]))
    }
}

impl Operation for EntraApplicationRegistrationOwnerListRequest {
    type Subspace = SingleActionSubspace;
    type Error = eyre::Report;
    type Output = Vec<Arc<EntraDirectoryObject>>;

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
            MicrosoftGraphHelper::new(
                format!(
                    "https://graph.microsoft.com/v1.0/applications/{}/owners",
                    self.application_object_id
                ),
                Some(self.cache_key()?),
                self.authentication,
            )
            .fetch_all(&executor)
            .await
        })
    }
}

cloud_terrastodon_registry::register_thing!(EntraApplicationRegistrationOwnerListRequest);
cloud_terrastodon_registry::register_arbitrary!(EntraApplicationRegistrationOwnerListRequest);
cloud_terrastodon_registry::register_operation!(EntraApplicationRegistrationOwnerListRequest);
