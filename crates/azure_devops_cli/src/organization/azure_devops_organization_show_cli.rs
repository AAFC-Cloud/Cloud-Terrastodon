use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountNamespace;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops::TrackedAzureDevOpsOrganization;
use cloud_terrastodon_azure_devops::TrackedAzureDevOpsOrganizationStore;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use eyre::bail;
use eyre::ensure;
use facet::Facet;
use facet::Shape;

/// Show the local registration for an Azure DevOps organization.
#[derive(Facet, Debug, Clone)]
pub struct AzureDevOpsOrganizationShowArgs {
    /// Azure DevOps organization name or URL.
    #[facet(figue::positional)]
    pub organization: AzureDevOpsOrganizationUrl,
    /// Fail when the local registration has no tenant association.
    #[facet(figue::named, default)]
    pub require_tenant: bool,
}

impl AzureDevOpsOrganizationShowArgs {
    pub fn output_shape(&self) -> &'static Shape {
        TrackedAzureDevOpsOrganization::SHAPE
    }

    pub async fn invoke(&self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        let scope = executor.account_scope();
        let Some(organization) = TrackedAzureDevOpsOrganizationStore::configured()
            .show(&self.organization)
            .await?
            .filter(|tracked| {
                scope.is_none_or(|scope| match scope.namespace() {
                    CloudTerrastodonAccountNamespace::Entra { tenant_id } => {
                        tracked.tenant_id == Some(*tenant_id)
                    }
                    CloudTerrastodonAccountNamespace::AzureDevOps { organization } => {
                        &tracked.url == organization && tracked.tenant_id.is_none()
                    }
                    _ => false,
                })
            })
        else {
            ensure!(scope.is_none(), "organization is unavailable in demo mode");
            bail!(
                "Azure DevOps organization '{}' is not tracked on this device",
                self.organization,
            );
        };
        ensure!(
            !self.require_tenant || organization.tenant_id.is_some(),
            "Azure DevOps organization '{url}' has no tracked tenant. Set one with `ct az devops org add \"{url}\" --tenant <tenant-id>`",
            url = self.organization,
        );
        Ok(CliOutput::facet(organization))
    }
}

cloud_terrastodon_registry::register_agent_command!(
    AzureDevOpsOrganizationShowArgs,
    ask_by_default: true,
    effects = [Read],
    requests = [],
    output_shape = TrackedAzureDevOpsOrganization::SHAPE,
);
