use cloud_terrastodon_auth_cli::resolve_local_account_filter;
use cloud_terrastodon_auth_cli::resolve_local_tenant_filter;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountNamespace;
use cloud_terrastodon_azure::AzureTenantArgument;
use cloud_terrastodon_azure::AzureTenantId;
use cloud_terrastodon_azure_devops::TrackedAzureDevOpsOrganization;
use cloud_terrastodon_azure_devops::TrackedAzureDevOpsOrganizationStore;
use cloud_terrastodon_cli_types::CloudTerrastodonAccountArgument;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::SingleActionSubspace;
use facet::Facet;
use facet::Shape;

/// List Azure DevOps organizations tracked on this device.
#[derive(Facet, Debug, Clone, Default)]
pub struct AzureDevOpsOrganizationListArgs {
    /// Filter tracked organizations by associated Azure tenant ID or tracked alias.
    #[facet(figue::named)]
    pub tenant: Option<AzureTenantArgument<'static>>,

    /// Filter tracked organizations accessible to this account ID or alias.
    /// Use --tenant to disambiguate aliases shared across tenants.
    #[facet(figue::named)]
    pub account: Option<CloudTerrastodonAccountArgument>,
}

impl AzureDevOpsOrganizationListArgs {
    fn filter_by_namespace(
        mut organizations: Vec<TrackedAzureDevOpsOrganization>,
        namespace: &CloudTerrastodonAccountNamespace,
    ) -> Vec<TrackedAzureDevOpsOrganization> {
        organizations.retain(|tracked| match namespace {
            CloudTerrastodonAccountNamespace::Entra { tenant_id } => {
                tracked.tenant_id == Some(*tenant_id)
            }
            CloudTerrastodonAccountNamespace::AzureDevOps { organization } => {
                &tracked.url == organization
            }
            _ => false,
        });
        organizations
    }

    fn filter_by_tenant(
        mut organizations: Vec<TrackedAzureDevOpsOrganization>,
        tenant_id: AzureTenantId,
    ) -> Vec<TrackedAzureDevOpsOrganization> {
        organizations.retain(|tracked| tracked.tenant_id == Some(tenant_id));
        organizations
    }
}

impl Operation for AzureDevOpsOrganizationListArgs {
    type Subspace = SingleActionSubspace;
    type Error = eyre::Report;
    type Output = Vec<TrackedAzureDevOpsOrganization>;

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

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            let organizations = TrackedAzureDevOpsOrganizationStore::configured()
                .list_visible(executor.account_scope())
                .await?;
            if let Some(account) = &self.account {
                let profile =
                    resolve_local_account_filter(account, self.tenant.as_ref(), &executor).await?;
                return Ok(Self::filter_by_namespace(organizations, &profile.namespace));
            }
            if let Some(tenant_id) =
                resolve_local_tenant_filter(self.tenant.as_ref(), &executor).await?
            {
                return Ok(Self::filter_by_tenant(organizations, tenant_id));
            }
            Ok(organizations)
        })
    }
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsOrganizationListArgs);

cloud_terrastodon_registry::register_operation!(
    AzureDevOpsOrganizationListArgs,
    cli {
        ask_by_default: true,
    },
);

#[cfg(test)]
mod tests {
    use super::*;
    use eyre::Result;

    #[test]
    fn parses_optional_account_and_tenant_flags_and_filters_organizations() -> Result<()> {
        let parsed: AzureDevOpsOrganizationListArgs =
            figue::from_slice(&["--account", "example-user", "--tenant", "personal"])
                .into_result()?
                .get();
        assert_eq!(parsed.account, Some("example-user".parse()?));
        assert_eq!(parsed.tenant, Some("personal".parse()?));

        let first_tenant: AzureTenantId = "10000000-0000-4000-8000-000000000001".parse()?;
        let second_tenant: AzureTenantId = "10000000-0000-4000-8000-000000000002".parse()?;
        let first_org = TrackedAzureDevOpsOrganization {
            url: "first-org".parse()?,
            tenant_id: Some(first_tenant),
        };
        let second_org = TrackedAzureDevOpsOrganization {
            url: "second-org".parse()?,
            tenant_id: Some(second_tenant),
        };
        let pat_org = TrackedAzureDevOpsOrganization {
            url: "https://ado.example.test/tfs/Collection".parse()?,
            tenant_id: None,
        };
        let all = vec![first_org.clone(), second_org.clone(), pat_org.clone()];

        assert_eq!(
            AzureDevOpsOrganizationListArgs::filter_by_tenant(all.clone(), first_tenant),
            std::slice::from_ref(&first_org)
        );
        assert_eq!(
            AzureDevOpsOrganizationListArgs::filter_by_namespace(
                all.clone(),
                &CloudTerrastodonAccountNamespace::Entra {
                    tenant_id: second_tenant,
                },
            ),
            [second_org]
        );
        assert_eq!(
            AzureDevOpsOrganizationListArgs::filter_by_namespace(
                all,
                &CloudTerrastodonAccountNamespace::AzureDevOps {
                    organization: pat_org.url.clone(),
                },
            ),
            [pat_org]
        );
        Ok(())
    }
}
