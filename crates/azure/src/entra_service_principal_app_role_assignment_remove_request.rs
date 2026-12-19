use crate::EntraServicePrincipalAppRoleAssignmentListRequest;
use arbitrary::Arbitrary;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_azure_types::EntraAppRoleAssignmentId;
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
use cloud_terrastodon_pathing::sanitize_windows_path_component;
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

/// [Revoke one outbound application permission](https://learn.microsoft.com/graph/api/serviceprincipal-delete-approleassignments?view=graph-rest-1.0).
/// Use the client relationship so Graph scopes deletion to the specified
/// client even if the supplied assignment belongs to a different principal.
#[derive(Debug, Arbitrary, Facet)]
pub struct EntraServicePrincipalAppRoleAssignmentRemoveRequest {
    pub authentication: AzureBearerAuthenticationSelection,
    pub service_principal_id: EntraServicePrincipalObjectId,
    pub assignment_id: EntraAppRoleAssignmentId,
}

impl InvalidatesOwnCacheKey for EntraServicePrincipalAppRoleAssignmentRemoveRequest {}

impl HasCacheKey for EntraServicePrincipalAppRoleAssignmentRemoveRequest {
    fn cache_key(&self) -> eyre::Result<CacheKey> {
        // Graph assignment IDs are opaque and case-sensitive; include a digest
        // suffix so IDs differing only in case cannot collide on Windows.
        let digest = blake3::hash(self.assignment_id.as_str().as_bytes()).to_hex();
        let assignment_segment = format!(
            "{}-{}",
            sanitize_windows_path_component(self.assignment_id.as_str()),
            &digest.as_str()[..16]
        );
        Ok(CacheKey {
            scope: CacheScope::try_from_relative_path(PathBuf::from_iter([
                "ms",
                "graph",
                "DELETE",
                "service-principals",
                &self.authentication.tenant_id.to_string(),
                &self.service_principal_id.to_string(),
                "app-role-assignments",
                &assignment_segment,
            ]))?,
            valid_for: Duration::ZERO,
        })
    }
}

impl Operation for EntraServicePrincipalAppRoleAssignmentRemoveRequest {
    type Subspace = SingleActionSubspace;
    type Output = EntraAppRoleAssignmentId;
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
            let mut url = Url::parse(&format!(
                "https://graph.microsoft.com/v1.0/servicePrincipals/{}/appRoleAssignments",
                self.service_principal_id
            ))?;
            url.path_segments_mut()
                .map_err(|()| eyre::eyre!("Graph assignment URL cannot contain path segments"))?
                .push(self.assignment_id.as_str());
            let request = RestRequest::from_method_and_url(Method::DELETE, url)?
                .authentication(self.authentication.into())
                .cache(self.cache_key()?);
            executor
                .deferred(
                    "Finish the app role revocation and refresh the client assignment cache",
                    async move |executor| {
                        let execution = request
                            .receive_raw_with_decoder(
                                |response| {
                                    response.error_for_status()?;
                                    eyre::ensure!(
                                        response.status == StatusCode::NO_CONTENT,
                                        "Expected 204 No Content when revoking app role assignment {} on service principal {}, got {}",
                                        self.assignment_id.as_str(),
                                        self.service_principal_id,
                                        response.status
                                    );
                                    Ok(self.assignment_id)
                                },
                                &executor,
                            )
                            .await;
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

cloud_terrastodon_registry::register_thing!(EntraServicePrincipalAppRoleAssignmentRemoveRequest);
cloud_terrastodon_registry::register_arbitrary!(
    EntraServicePrincipalAppRoleAssignmentRemoveRequest
);
cloud_terrastodon_registry::register_operation!(
    EntraServicePrincipalAppRoleAssignmentRemoveRequest
);

#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_auth_types::AzureBearerAuthSource;

    #[test]
    fn cache_key_disambiguates_case_sensitive_assignment_ids() -> eyre::Result<()> {
        let auth = AzureBearerAuthenticationSelection {
            account_id: "00000000-0000-0000-0000-000000000000".parse()?,
            auth_source: AzureBearerAuthSource::AzureCli,
            tenant_id: "00000000-0000-0000-0000-000000000000".parse()?,
        };
        let sp: EntraServicePrincipalObjectId = "00000000-0000-0000-0000-000000000000".parse()?;
        let upper = EntraServicePrincipalAppRoleAssignmentRemoveRequest {
            authentication: auth,
            service_principal_id: sp,
            assignment_id: "Aa-_91+Z=".parse()?,
        }
        .cache_key()?;
        let lower = EntraServicePrincipalAppRoleAssignmentRemoveRequest {
            authentication: auth,
            service_principal_id: sp,
            assignment_id: "aa-_91+z=".parse()?,
        }
        .cache_key()?;
        let lower_case = |scope: &CacheScope| {
            scope
                .components()
                .iter()
                .map(|c| c.to_ascii_lowercase())
                .collect::<Vec<_>>()
        };
        assert_ne!(lower_case(&upper.scope), lower_case(&lower.scope));
        Ok(())
    }
}
