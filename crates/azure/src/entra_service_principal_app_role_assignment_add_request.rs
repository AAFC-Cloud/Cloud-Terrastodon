use crate::EntraServicePrincipalAppRoleAssignmentListRequest;
use arbitrary::Arbitrary;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_azure_types::EntraAppRoleAssignment;
use cloud_terrastodon_azure_types::EntraServicePrincipalAppRoleAssignmentBody;
use cloud_terrastodon_azure_types::EntraServicePrincipalApplicationRoleId;
use cloud_terrastodon_azure_types::EntraServicePrincipalObjectId;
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
use http::StatusCode;
use std::path::PathBuf;
use std::time::Duration;
use url::Url;

/// [Grant an app role through the resource service principal](https://learn.microsoft.com/graph/api/serviceprincipal-post-approleassignedto?view=graph-rest-1.0).
/// The client receives this application permission in the selected tenant.
#[derive(Debug, Arbitrary, Facet)]
pub struct EntraServicePrincipalAppRoleAssignmentAddRequest {
    pub authentication: AzureBearerAuthenticationSelection,
    pub service_principal_id: EntraServicePrincipalObjectId,
    pub resource_id: EntraServicePrincipalObjectId,
    pub app_role_id: EntraServicePrincipalApplicationRoleId,
}

impl InvalidatesOwnCacheKey for EntraServicePrincipalAppRoleAssignmentAddRequest {}

impl HasCacheKey for EntraServicePrincipalAppRoleAssignmentAddRequest {
    fn cache_key(&self) -> eyre::Result<CacheKey> {
        Ok(CacheKey {
            scope: CacheScope::try_from_relative_path(PathBuf::from_iter([
                "ms",
                "graph",
                "POST",
                "service-principals",
                &self.authentication.tenant_id.to_string(),
                &self.service_principal_id.to_string(),
                "app-role-assignments",
                &self.resource_id.to_string(),
                &self.app_role_id.to_string(),
            ]))?,
            valid_for: Duration::ZERO,
        })
    }
}

impl Operation for EntraServicePrincipalAppRoleAssignmentAddRequest {
    type Subspace = SingleActionSubspace;
    type Output = EntraAppRoleAssignment;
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
            let url = Url::parse(&format!(
                "https://graph.microsoft.com/v1.0/servicePrincipals/{}/appRoleAssignedTo",
                self.resource_id
            ))?;
            let body = EntraServicePrincipalAppRoleAssignmentBody {
                principal_id: self.service_principal_id,
                resource_id: self.resource_id,
                app_role_id: self.app_role_id,
            };
            let request = RestRequest::from_method_and_url(Method::POST, url)?
                .body(facet_json::to_string(&body)?)
                .authentication(self.authentication.into())
                .cache(self.cache_key()?);
            executor
                .deferred(
                    "Finish the app role grant and refresh the client assignment cache",
                    async move |executor| {
                        let execution = request
                            .receive_with_mapper(
                                |assignment: EntraAppRoleAssignment, response| {
                                    eyre::ensure!(
                                        response.status == StatusCode::CREATED,
                                        "Expected 201 Created when granting app role {} on resource {} to service principal {}, got {}",
                                        self.app_role_id,
                                        self.resource_id,
                                        self.service_principal_id,
                                        response.status
                                    );
                                    eyre::ensure!(
                                        assignment.principal_id.as_ref()
                                            == self.service_principal_id.as_ref()
                                            && assignment.resource_id == self.resource_id
                                            && assignment.app_role_id == self.app_role_id,
                                        "Graph returned a different app role assignment (principal {}, resource {}, app role {}) than requested (principal {}, resource {}, app role {})",
                                        assignment.principal_id,
                                        assignment.resource_id,
                                        assignment.app_role_id,
                                        self.service_principal_id,
                                        self.resource_id,
                                        self.app_role_id
                                    );
                                    Ok((assignment, ()))
                                },
                                &executor,
                            )
                            .await
                            .map(|(assignment, ())| assignment);
                        // A response or decoding failure can follow a committed write.
                        let invalidation = EntraServicePrincipalAppRoleAssignmentListRequest {
                            authentication: self.authentication,
                            service_principal_id: self.service_principal_id,
                        }
                        .execute(&executor)
                        .invalidate()
                        .await;
                        match (execution, invalidation) {
                            (Ok(result), Ok(())) => Ok(result),
                            (Err(error), Ok(())) | (Ok(_), Err(error)) => Err(error),
                            (Err(error), Err(cleanup)) => Err(error.wrap_err(format!(
                                "App role assignment cache invalidation also failed: {cleanup:#}"
                            ))),
                        }
                    },
                )
                .await
        })
    }
}

cloud_terrastodon_registry::register_thing!(EntraServicePrincipalAppRoleAssignmentAddRequest);
cloud_terrastodon_registry::register_arbitrary!(EntraServicePrincipalAppRoleAssignmentAddRequest);
cloud_terrastodon_registry::register_operation!(EntraServicePrincipalAppRoleAssignmentAddRequest);
