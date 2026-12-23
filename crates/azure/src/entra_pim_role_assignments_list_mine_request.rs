use crate::EntraCurrentUserRequest;
use arbitrary::Arbitrary;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_azure_types::EntraPimCollectionResponse;
use cloud_terrastodon_azure_types::GovernanceRoleAssignment;
use cloud_terrastodon_cache::CacheInvalidationKeys;
use cloud_terrastodon_cache::CacheKey;
use cloud_terrastodon_cache::CacheOperationOwner;
use cloud_terrastodon_cache::CacheScope;
use cloud_terrastodon_cache::HasCacheKey;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_execution::action_subspace_ref;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::SingleActionSubspace;
use cloud_terrastodon_rest::RestRequest;
use eyre::Result;
use facet::Facet;
use facet::Shape;
use http::Method;
use std::sync::Arc;
use std::time::Duration;
use url::Url;

/// List the current delegated user's eligible and active [PIM assignments](https://learn.microsoft.com/graph/api/resources/governanceroleassignment?view=graph-rest-beta).
#[derive(Arbitrary, Facet)]
pub struct EntraPimRoleAssignmentsListMineRequest {
    pub authentication: AzureBearerAuthenticationSelection,
}

impl HasCacheKey for EntraPimRoleAssignmentsListMineRequest {
    fn cache_key(&self) -> Result<CacheKey> {
        Ok(CacheKey {
            scope: CacheScope::try_from_components([
                "graph",
                "beta",
                "tenants",
                &self.authentication.tenant_id.to_string(),
                "pim",
                "me",
                "role-assignments",
            ])?,
            valid_for: Duration::from_secs(3600),
        })
    }
}
impl CacheInvalidationKeys for EntraPimRoleAssignmentsListMineRequest {
    fn cache_keys_to_invalidate(&self) -> Result<Vec<CacheKey>> {
        Ok(vec![
            self.cache_key()?,
            EntraCurrentUserRequest {
                authentication: self.authentication,
            }
            .cache_key()?,
        ])
    }
}
impl Operation for EntraPimRoleAssignmentsListMineRequest {
    type Subspace = SingleActionSubspace;
    type Error = eyre::Report;
    type Output = Vec<Arc<GovernanceRoleAssignment>>;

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
            &[Effect::Read],
            [action_subspace_ref::<EntraCurrentUserRequest>(
                SingleActionSubspace::Default,
            )],
        )
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            let executor = executor.with_authentication_lease(&self.authentication.into())?;
            let principal = EntraCurrentUserRequest {
                authentication: self.authentication,
            }
            .execute(&executor)
            .await?;
            let initial_url = Url::parse(&format!(
                "https://graph.microsoft.com/beta/privilegedAccess/aadroles/roleAssignments?$filter=(subject/id eq '{}') and (assignmentState in ('Eligible', 'Active'))&$select=assignmentState,endDateTime,id,linkedEligibleRoleAssignmentId,memberType,roleDefinitionId,startDateTime,status,subjectId",
                principal.id,
            ))?;
            let mut next = Some(initial_url.clone());
            let mut visited = std::collections::HashSet::new();
            let mut values = Vec::new();
            let mut page_index = 0usize;
            while let Some(url) = next {
                executor.cancellation().bail_if_cancelled()?;
                eyre::ensure!(
                    url.origin() == initial_url.origin()
                        && url.path() == initial_url.path()
                        && url.username().is_empty()
                        && url.password().is_none()
                        && url.fragment().is_none(),
                    "Graph PIM continuation left the selected resource"
                );
                eyre::ensure!(
                    visited.insert(url.clone()),
                    "Graph PIM continuation repeated a page"
                );
                let request = RestRequest::from_method_and_url(Method::GET, url)?
                    .authentication(self.authentication.into())
                    .cache(self.cache_key()?.join(format!("pages/{page_index}"))?);
                let mut result = request
                    .clone()
                    .receive_cached::<EntraPimCollectionResponse<GovernanceRoleAssignment>>(
                        &executor,
                        CacheOperationOwner::of::<Self>(),
                    )
                    .await;
                if result.is_err() {
                    executor.cancellation().bail_if_cancelled()?;
                    // Preserve the existing single retry for transient gateway errors.
                    result = request
                        .receive_cached(&executor, CacheOperationOwner::of::<Self>())
                        .await;
                }
                let response = result?;
                values.extend(response.value.iter().cloned());
                next = response.next_link.clone();
                page_index += 1;
            }
            Ok(values)
        })
    }
}
cloud_terrastodon_registry::register_thing!(EntraPimRoleAssignmentsListMineRequest);
cloud_terrastodon_registry::register_arbitrary!(EntraPimRoleAssignmentsListMineRequest);
cloud_terrastodon_registry::register_operation!(EntraPimRoleAssignmentsListMineRequest);

cloud_terrastodon_registry_execution::register_runtime_test!(
    EntraPimRoleAssignmentsListMineRequest,
    name = "entra-pim-role-assignments-list-mine",
    cached
);
