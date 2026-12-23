use crate::ResourceGraphHelper;
use arbitrary::Arbitrary;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_azure_types::RoleAssignment;
use cloud_terrastodon_cache::ArtifactObservation;
use cloud_terrastodon_cache::CacheKey;
use cloud_terrastodon_cache::CacheOperationOwner;
use cloud_terrastodon_cache::ExecutorKind;
use cloud_terrastodon_cache::HasCacheKey;
use cloud_terrastodon_cache::InvalidatesOwnCacheKey;
use cloud_terrastodon_cache::NonEmptyString;
use cloud_terrastodon_cache::WorkOutput;
use cloud_terrastodon_cache::WorkReuse;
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

/// Fetches all AzureRM role assignments.
///
/// Uses the authorization resources table in
/// [Resource Graph 2022-10-01](https://learn.microsoft.com/rest/api/azureresourcegraph/resourcegraph/resources/resources?view=rest-azureresourcegraph-resourcegraph-2022-10-01).
/// These are Azure RBAC assignments, distinct from Entra directory roles. The
/// executor shares the assembled list and records its page dependencies in memory.
#[must_use = "Bind this request to an executor and await its execution"]
#[derive(Debug, Clone, Facet, Arbitrary)]
#[facet(traits(Clone))]
pub struct AzureRoleAssignmentListRequest {
    pub authentication: AzureBearerAuthenticationSelection,
}

impl InvalidatesOwnCacheKey for AzureRoleAssignmentListRequest {}

impl HasCacheKey for AzureRoleAssignmentListRequest {
    fn cache_key(&self) -> eyre::Result<CacheKey> {
        CacheKey::from_relative_path(PathBuf::from_iter([
            "az",
            "resource_graph",
            "role_assignments",
            self.authentication.tenant_id.to_string().as_str(),
        ]))
    }
}

impl Operation for AzureRoleAssignmentListRequest {
    type Subspace = SingleActionSubspace;
    type Error = eyre::Report;
    type Output = Arc<Vec<Arc<RoleAssignment>>>;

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
            let selection = self.authentication.into();
            executor
                .cached_work(
                    ExecutorKind::InProcess,
                    self.cache_key()?,
                    CacheOperationOwner::of::<Self>(),
                    &selection,
                    NonEmptyString::new("list")?,
                    WorkReuse::ReusableRead,
                    move |child| async move {
                        debug!("Fetching role assignments");
                        let mut query = ResourceGraphHelper::new(
                            r#"
authorizationresources
| where type =~ "microsoft.authorization/roleassignments"
| project
    id,
    scope=properties.scope,
    role_definition_id=properties.roleDefinitionId,
    principal_id=properties.principalId,
    principal_type=properties.principalType,
    condition=properties.condition
"#,
                            Some(self.cache_key()?),
                            self.authentication,
                        );
                        let role_assignments: Vec<Arc<RoleAssignment>> =
                            query.collect_all(&child).await?;
                        debug!("Found {} role assignments", role_assignments.len());
                        Ok(WorkOutput::new(
                            role_assignments,
                            ArtifactObservation::now(),
                        ))
                    },
                )?
                .await
        })
    }
}

cloud_terrastodon_registry::register_thing!(AzureRoleAssignmentListRequest);
cloud_terrastodon_registry::register_arbitrary!(AzureRoleAssignmentListRequest);
cloud_terrastodon_registry::register_operation!(AzureRoleAssignmentListRequest);

cloud_terrastodon_registry_execution::register_runtime_test!(
    AzureRoleAssignmentListRequest,
    name = "role-assignment-list",
    cached
);
