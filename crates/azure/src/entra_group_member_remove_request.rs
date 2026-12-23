use arbitrary::Arbitrary;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_azure_types::EntraGroupId;
use cloud_terrastodon_azure_types::EntraPrincipalId;
use cloud_terrastodon_cache::CacheKey;
use cloud_terrastodon_cache::CacheScope;
use cloud_terrastodon_cache::HasCacheKey;
use cloud_terrastodon_cache::InvalidatesOwnCacheKey;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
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
use std::time::Duration;
use url::Url;

/// Remove a group membership using Graph's [$ref endpoint](https://learn.microsoft.com/graph/api/group-delete-members?view=graph-rest-1.0).
/// The directory object itself is never the DELETE target.
#[derive(Debug, Arbitrary, Facet)]
pub struct EntraGroupMemberRemoveRequest {
    pub authentication: AzureBearerAuthenticationSelection,

    pub group_id: EntraGroupId,
    pub member_id: EntraPrincipalId,
}

impl InvalidatesOwnCacheKey for EntraGroupMemberRemoveRequest {}

impl HasCacheKey for EntraGroupMemberRemoveRequest {
    fn cache_key(&self) -> eyre::Result<CacheKey> {
        Ok(CacheKey {
            scope: CacheScope::try_from_relative_path(PathBuf::from_iter([
                "az",
                "rest",
                "tenants",
                self.authentication.tenant_id.to_string().as_str(),
                "ad",
                "group",
                "member",
                "remove",
                self.group_id.to_string().as_str(),
                self.member_id.to_string().as_str(),
            ]))?,
            valid_for: Duration::ZERO,
        })
    }
}

impl Operation for EntraGroupMemberRemoveRequest {
    type Subspace = SingleActionSubspace;
    type Output = ();
    type Error = eyre::Report;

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
        ActionSubspaceSpec::leaf(&[Effect::Write])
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
            // Omitting /$ref can delete the directory object itself; retain it literally.
            let url = Url::parse(&format!(
                "https://graph.microsoft.com/v1.0/groups/{}/members/{}/$ref",
                self.group_id, self.member_id
            ))?;
            executor
                .deferred(
                    "removing a group member and invalidating its membership inventory",
                    |executor| async move {
                        let execution = RestRequest::from_method_and_url(Method::DELETE, url)?
                            .authentication(self.authentication.into())
                            .cache(self.cache_key()?)
                            .receive_raw_with_decoder(
                                |response| {
                                    response.error_for_status()?;
                                    eyre::ensure!(
                                        response.status == http::StatusCode::NO_CONTENT,
                                        "removing a group membership requires a 204 response"
                                    );
                                    Ok(())
                                },
                                &executor,
                            )
                            .await;
                        // Even a failed response can follow a successful mutation.
                        let invalidation = crate::EntraGroupMembersListRequest {
                            group_id: (self.group_id),
                            authentication: self.authentication,
                        }
                        .execute(&executor)
                        .invalidate()
                        .await;
                        match (execution, invalidation) {
                            (Ok(()), Ok(())) => Ok(()),
                            (Err(error), Ok(())) | (Ok(()), Err(error)) => Err(error),
                            (Err(error), Err(invalidation)) => Err(error.wrap_err(format!(
                                "membership inventory invalidation also failed: {invalidation:#}"
                            ))),
                        }
                    },
                )
                .await?;
            Ok(())
        })
    }
}

cloud_terrastodon_registry::register_thing!(EntraGroupMemberRemoveRequest);
cloud_terrastodon_registry::register_arbitrary!(EntraGroupMemberRemoveRequest);
cloud_terrastodon_registry::register_operation!(EntraGroupMemberRemoveRequest);
