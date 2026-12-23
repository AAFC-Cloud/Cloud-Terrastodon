use crate::GiteaInstanceUrl;
use crate::GiteaOrganizationListRequest;
use crate::GiteaOrganizationRepoListRequest;
use crate::GiteaRepo;
use crate::GiteaRepoSearchRequest;
use crate::GiteaUserCurrentRepoListRequest;
use crate::GiteaUserListRequest;
use crate::GiteaUserRepoListRequest;
use crate::dedupe_repositories;
use arbitrary::Arbitrary;
use cloud_terrastodon_auth_types::AuthenticationSelection;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountId;
use cloud_terrastodon_cache::CacheKey;
use cloud_terrastodon_cache::CacheScope;
use cloud_terrastodon_cache::HasCacheKey;
use cloud_terrastodon_cache::InvalidatesOwnCacheKey;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_execution::action_subspace_ref;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::SingleActionSubspace;
use facet::Facet;
use facet::Shape;
use std::borrow::Cow;
use std::time::Duration;

#[must_use = "This is a future request, you must .execute it"]
#[derive(Debug, Clone, Facet)]
#[facet(traits(Clone))]
pub struct GiteaRepoListRequest<'a> {
    pub tenant: Cow<'a, GiteaInstanceUrl>,
    pub account_id: CloudTerrastodonAccountId,
}

impl<'a> Arbitrary<'a> for GiteaRepoListRequest<'static> {
    fn arbitrary(u: &mut arbitrary::Unstructured<'a>) -> arbitrary::Result<Self> {
        Ok(Self {
            tenant: Cow::Owned(GiteaInstanceUrl::arbitrary(u)?),
            account_id: CloudTerrastodonAccountId::arbitrary(u)?,
        })
    }
}

impl InvalidatesOwnCacheKey for GiteaRepoListRequest<'_> {}

impl HasCacheKey for GiteaRepoListRequest<'_> {
    fn cache_key(&self) -> eyre::Result<CacheKey> {
        Ok(CacheKey {
            scope: CacheScope::try_from_components([
                "tea",
                self.tenant.storage_key().as_str(),
                "repositories",
                "enumerate",
                "combined",
            ])?,
            valid_for: Duration::ZERO,
        })
    }
}

impl Operation for GiteaRepoListRequest<'_> {
    type Subspace = SingleActionSubspace;
    type Error = eyre::Report;
    type Output = Vec<GiteaRepo>;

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
                action_subspace_ref::<GiteaRepoSearchRequest<'static>>(
                    SingleActionSubspace::Default,
                ),
                action_subspace_ref::<GiteaUserCurrentRepoListRequest<'static>>(
                    SingleActionSubspace::Default,
                ),
                action_subspace_ref::<GiteaOrganizationListRequest<'static>>(
                    SingleActionSubspace::Default,
                ),
                action_subspace_ref::<GiteaOrganizationRepoListRequest<'static>>(
                    SingleActionSubspace::Default,
                ),
                action_subspace_ref::<GiteaUserListRequest<'static>>(SingleActionSubspace::Default),
                action_subspace_ref::<GiteaUserRepoListRequest<'static>>(
                    SingleActionSubspace::Default,
                ),
            ],
        )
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
            let executor = executor.with_authentication_lease(&AuthenticationSelection::Gitea {
                account_id: self.account_id,
            })?;
            let mut repositories = Vec::new();
            repositories.extend(
                GiteaRepoSearchRequest {
                    account_id: self.account_id,
                    tenant: Cow::Borrowed(self.tenant.as_ref()),
                }
                .execute(&executor)
                .await?,
            );
            repositories.extend(
                GiteaUserCurrentRepoListRequest {
                    account_id: self.account_id,
                    tenant: Cow::Borrowed(self.tenant.as_ref()),
                }
                .execute(&executor)
                .await?,
            );

            let organizations = GiteaOrganizationListRequest {
                account_id: self.account_id,
                tenant: Cow::Borrowed(self.tenant.as_ref()),
            }
            .execute(&executor)
            .await?;
            for organization in &organizations {
                executor.cancellation().bail_if_cancelled()?;
                repositories.extend(
                    GiteaOrganizationRepoListRequest {
                        account_id: self.account_id,
                        tenant: Cow::Borrowed(self.tenant.as_ref()),
                        organization_name: Cow::Borrowed(&organization.username),
                    }
                    .execute(&executor)
                    .await?,
                );
            }

            let users = GiteaUserListRequest {
                account_id: self.account_id,
                tenant: Cow::Borrowed(self.tenant.as_ref()),
            }
            .execute(&executor)
            .await?;
            for user in &users {
                executor.cancellation().bail_if_cancelled()?;
                repositories.extend(
                    GiteaUserRepoListRequest {
                        account_id: self.account_id,
                        tenant: Cow::Borrowed(self.tenant.as_ref()),
                        username: Cow::Borrowed(&user.login),
                    }
                    .execute(&executor)
                    .await?,
                );
            }

            executor.cancellation().bail_if_cancelled()?;
            Ok(dedupe_repositories(repositories))
        })
    }
}

cloud_terrastodon_registry::register_thing!(GiteaRepoListRequest<'static>);
cloud_terrastodon_registry::register_arbitrary!(GiteaRepoListRequest<'static>);
cloud_terrastodon_registry::register_operation!(GiteaRepoListRequest<'static>);

cloud_terrastodon_registry_execution::register_runtime_test!(
    GiteaRepoListRequest<'static>,
    name = "gitea-repo-list",
    cached
);
