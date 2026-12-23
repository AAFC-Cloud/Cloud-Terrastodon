use crate::EntraApplicationRegistrationGetRequest;
use crate::EntraServicePrincipalApiPermissionCatalogueGetRequest;
use arbitrary::Arbitrary;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_azure_types::EntraApplicationObjectId;
use cloud_terrastodon_azure_types::EntraConfiguredApiPermission;
use cloud_terrastodon_azure_types::EntraConfiguredApiPermissions;
use cloud_terrastodon_azure_types::EntraServicePrincipalLookupId;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ConcurrentIteratorExt;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_execution::action_subspace_ref;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::SingleActionSubspace;
use facet::Facet;
use facet::Shape;
use std::collections::HashMap;
use std::num::NonZeroUsize;
use tracing::warn;

/// Read [configured API permissions](https://learn.microsoft.com/graph/api/resources/requiredresourceaccess?view=graph-rest-1.0)
/// and resolve declarations using the target APIs' tenant-local service principals.
#[must_use = "Bind this request to an executor and await its execution"]
#[derive(Arbitrary, Facet)]
pub struct EntraApplicationRegistrationApiPermissionsRequest {
    pub authentication: AzureBearerAuthenticationSelection,
    pub application_object_id: EntraApplicationObjectId,
    /// Refresh the manifest and each API catalogue.
    pub refresh: bool,
}

impl Operation for EntraApplicationRegistrationApiPermissionsRequest {
    type Subspace = SingleActionSubspace;
    type Error = eyre::Report;
    type Output = Vec<EntraConfiguredApiPermissions>;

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
                action_subspace_ref::<EntraApplicationRegistrationGetRequest>(
                    SingleActionSubspace::Default,
                ),
                action_subspace_ref::<EntraServicePrincipalApiPermissionCatalogueGetRequest>(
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
    {
        Box::pin(async move {
            let executor = executor.with_authentication_lease(&self.authentication.into())?;
            let application = EntraApplicationRegistrationGetRequest {
                authentication: self.authentication,
                application_object_id: self.application_object_id,
            }
            .execute(&executor)
            .with_invalidation(self.refresh)
            .await?;
            executor.cancellation().bail_if_cancelled()?;

            // Query each API once, in the order it is first referenced in the manifest.
            let mut positions = HashMap::new();
            let mut declarations = Vec::new();
            for api in &application.required_resource_access {
                let index = *positions.entry(api.resource_app_id).or_insert_with(|| {
                    let index = declarations.len();
                    declarations.push((api.resource_app_id, Vec::new()));
                    index
                });
                declarations[index].1.extend(&api.resource_access);
            }
            declarations.into_iter().map_concurrent(
                &executor,
                NonZeroUsize::MIN.saturating_add(3),
                async |child, (resource_app_id, declarations)| {
                    let response = EntraServicePrincipalApiPermissionCatalogueGetRequest {
                        authentication: self.authentication,
                        lookup: EntraServicePrincipalLookupId::ApplicationClientId(resource_app_id),
                    }
                    .execute(&child)
                    .with_invalidation(self.refresh)
                    .await;
                    child.cancellation().bail_if_cancelled()?;

                    let (catalogue, lookup_error) = match response {
                        Ok(catalogue) => (Some(catalogue), None),
                        Err(error) => {
                            warn!(%resource_app_id, %error, "Could not resolve configured API permissions");
                            (None, Some(format!("{error:#}")))
                        }
                    };
                    let api_display_name = catalogue.as_ref().and_then(|api| {
                        [api.app_display_name.as_deref(), Some(&api.display_name)]
                            .into_iter()
                            .flatten()
                            .find(|label| !label.trim().is_empty())
                            .map(str::to_owned)
                    });
                    eyre::Ok(EntraConfiguredApiPermissions {
                        resource_app_id,
                        resource_service_principal_id: catalogue.as_ref().map(|api| api.id),
                        api_display_name,
                        resource_access: declarations.into_iter().map(|permission| {
                            EntraConfiguredApiPermission::resolve(permission, catalogue.as_deref())
                        }).collect(),
                        lookup_error,
                    })
                },
            ).await
        })
    }
}

cloud_terrastodon_registry::register_thing!(EntraApplicationRegistrationApiPermissionsRequest);
cloud_terrastodon_registry::register_arbitrary!(EntraApplicationRegistrationApiPermissionsRequest);
cloud_terrastodon_registry::register_operation!(EntraApplicationRegistrationApiPermissionsRequest);
