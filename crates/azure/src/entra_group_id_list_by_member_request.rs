use arbitrary::Arbitrary;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_azure_types::EntraGroupId;
use cloud_terrastodon_azure_types::EntraPrincipalId;
use cloud_terrastodon_azure_types::MicrosoftGraphResponse;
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
use facet::Facet;
use facet::Shape;
use http::Method;
use std::path::PathBuf;
use std::sync::Arc;

/// List transitive group IDs for a directory object, including non-security groups.
/// [Microsoft Graph v1.0 getMemberGroups](https://learn.microsoft.com/graph/api/directoryobject-getmembergroups?view=graph-rest-1.0).
/// Graph reports an error when its result-size limit is exceeded.
#[derive(Arbitrary, Facet)]
pub struct EntraGroupIdListByMemberRequest {
    pub principal_id: EntraPrincipalId,
    pub authentication: AzureBearerAuthenticationSelection,
}

impl HasCacheKey for EntraGroupIdListByMemberRequest {
    fn cache_key(&self) -> eyre::Result<CacheKey> {
        CacheKey::from_relative_path(PathBuf::from_iter([
            "ms".to_string(),
            "graph".to_string(),
            "POST".to_string(),
            "entra_member_group_ids".to_string(),
            self.authentication.tenant_id.to_string(),
            self.principal_id.to_string(),
        ]))
    }
}

impl InvalidatesOwnCacheKey for EntraGroupIdListByMemberRequest {}

impl Operation for EntraGroupIdListByMemberRequest {
    type Subspace = SingleActionSubspace;
    type Error = eyre::Report;
    type Output = Arc<MicrosoftGraphResponse<EntraGroupId>>;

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
    {
        Box::pin(async move {
            let executor = executor.with_authentication_lease(&self.authentication.into())?;
            RestRequest::new(
                Method::POST,
                format!(
                    "https://graph.microsoft.com/v1.0/directoryObjects/{}/getMemberGroups",
                    self.principal_id
                ),
            )?
            // This POST is an observation, with no directory mutation.
            .cancellation_safe()
            .authentication(self.authentication.into())
            .body("{\"securityEnabledOnly\":false}")
            .cache(self.cache_key()?)
            .receive_cached(&executor, CacheOperationOwner::of::<Self>())
            .await
        })
    }
}

cloud_terrastodon_registry::register_thing!(EntraGroupIdListByMemberRequest);
cloud_terrastodon_registry::register_thing!(collection MicrosoftGraphResponse<EntraGroupId>);
cloud_terrastodon_registry::register_arbitrary!(MicrosoftGraphResponse<EntraGroupId>);
cloud_terrastodon_registry::register_arbitrary!(EntraGroupIdListByMemberRequest);
cloud_terrastodon_registry::register_operation!(EntraGroupIdListByMemberRequest);
cloud_terrastodon_registry_execution::register_runtime_test!(
    EntraGroupIdListByMemberRequest,
    name = "entra-group-id-list-by-member",
    cached
);
