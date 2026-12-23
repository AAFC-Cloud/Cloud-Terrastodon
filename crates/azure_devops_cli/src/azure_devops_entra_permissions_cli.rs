use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureAuthenticationArgs;
use cloud_terrastodon_azure::EntraApplicationObjectId;
use cloud_terrastodon_azure::EntraApplicationRegistrationGetRequest;
use cloud_terrastodon_azure::EntraGroupId;
use cloud_terrastodon_azure::EntraUserId;
use cloud_terrastodon_azure_devops::AzureDevOpsEntraPermissionOrganization;
use cloud_terrastodon_azure_devops::AzureDevOpsEntraPermissionSubject;
use cloud_terrastodon_azure_devops::AzureDevOpsIdentityPermissionsRequest;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationEntraUsersListRequest;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationGroupsListRequest;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationServicePrincipalsListRequest;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops::TrackedAzureDevOpsOrganizationStore;
use cloud_terrastodon_azure_devops::scan_azure_devops_entra_permissions;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_execution::ResolvedAuthenticationScope;
use cloud_terrastodon_execution::action_subspace_ref;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::SingleActionSubspace;
use eyre::Result;
use eyre::WrapErr;
use eyre::bail;
use eyre::ensure;
use facet::Facet;
use facet::Shape;

/// Find Azure DevOps grants for an Entra user, group, or app registration across tracked organizations.
#[derive(Facet, Debug, Clone)]
pub struct AzureDevOpsEntraPermissionsArgs {
    /// Entra user object ID.
    #[facet(figue::named)]
    pub user: Option<EntraUserId>,
    /// Entra group object ID.
    #[facet(figue::named)]
    pub group: Option<EntraGroupId>,
    /// Entra app registration object ID.
    #[facet(figue::named)]
    pub application: Option<EntraApplicationObjectId>,
    /// Restrict the scan to this tracked organization. Repeat to select multiple
    /// organizations. Omit to scan all organizations tracked for the selected tenant.
    #[facet(figue::named, figue::alias = "org", default)]
    pub organization: Vec<AzureDevOpsOrganizationUrl>,
    #[facet(flatten)]
    pub authentication: AzureAuthenticationArgs,
    /// Refresh cached identities and permission reports.
    #[facet(figue::named, default)]
    pub no_cache: bool,
}

impl Operation for AzureDevOpsEntraPermissionsArgs {
    type Subspace = SingleActionSubspace;
    type Output = Vec<AzureDevOpsEntraPermissionOrganization<String>>;
    type Error = eyre::Report;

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
        ActionSubspaceSpec::new(
            &[Effect::Read],
            [
                action_subspace_ref::<EntraApplicationRegistrationGetRequest>(
                    SingleActionSubspace::Default,
                ),
                action_subspace_ref::<AzureDevOpsOrganizationGroupsListRequest>(
                    SingleActionSubspace::Default,
                ),
                action_subspace_ref::<AzureDevOpsOrganizationEntraUsersListRequest>(
                    SingleActionSubspace::Default,
                ),
                action_subspace_ref::<AzureDevOpsOrganizationServicePrincipalsListRequest>(
                    SingleActionSubspace::Default,
                ),
                action_subspace_ref::<AzureDevOpsIdentityPermissionsRequest>(
                    SingleActionSubspace::Default,
                ),
            ],
        )
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            let principal_arguments = (self.user, self.group, self.application);
            ensure!(
                matches!(
                    principal_arguments,
                    (Some(_), None, None) | (None, Some(_), None) | (None, None, Some(_))
                ),
                "Specify exactly one of --user, --group, or --application"
            );
            let tenant_id = self.authentication.resolve_tenant_id(&executor).await?;
            let mut organizations = TrackedAzureDevOpsOrganizationStore::configured()
                .list_for_tenant(tenant_id)
                .await?;
            for url in &self.organization {
                ensure!(
                    organizations
                        .iter()
                        .any(|organization| organization.url == *url),
                    "Organization {url} is not tracked for tenant {tenant_id}; check its association with ct az devops org show"
                );
            }
            if !self.organization.is_empty() {
                organizations.retain(|organization| self.organization.contains(&organization.url));
            }
            let reports = if organizations.is_empty() {
                Vec::new()
            } else {
                let authentication = self.authentication.resolve(&executor).await?;
                let subject = match principal_arguments {
                    (Some(user), _, _) => AzureDevOpsEntraPermissionSubject::User(user),
                    (_, Some(group), _) => AzureDevOpsEntraPermissionSubject::Group(group),
                    (_, _, Some(application_object_id)) => {
                        let application = EntraApplicationRegistrationGetRequest {
                            authentication,
                            application_object_id,
                        }
                        .execute(&executor)
                        .with_invalidation(self.no_cache)
                        .await?;
                        AzureDevOpsEntraPermissionSubject::Application(application.app_id)
                    }
                    _ => {
                        bail!("Missing Entra principal to scan");
                    }
                };
                scan_azure_devops_entra_permissions(
                    organizations,
                    authentication,
                    subject,
                    self.no_cache,
                    &executor,
                )
                .await?
                .into_iter()
                .map(|organization| organization.map_failure(|error| format!("{error:#}")))
                .collect()
            };
            Ok(reports)
        })
    }
}

impl AzureDevOpsEntraPermissionsArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.execute(executor).await?))
    }
}

async fn prepare_azure_devops_entra_permissions(
    args: &mut AzureDevOpsEntraPermissionsArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(executor)
        .await
        .wrap_err("resolving the standalone shell's Azure identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsEntraPermissionsArgs);

cloud_terrastodon_registry::register_operation!(AzureDevOpsEntraPermissionsArgs, cli);

cloud_terrastodon_app::register_cli_prepare!(
    AzureDevOpsEntraPermissionsArgs,
    prepare_azure_devops_entra_permissions
);
