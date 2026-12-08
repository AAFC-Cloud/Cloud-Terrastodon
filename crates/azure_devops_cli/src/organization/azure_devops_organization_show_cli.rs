use cloud_terrastodon_app::CliCommand;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_app::CliPipelineInput;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops::TrackedAzureDevOpsOrganization;
use cloud_terrastodon_azure_devops::TrackedAzureDevOpsOrganizationStore;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::InvocationPlan;
use cloud_terrastodon_registry::Effect;
use eyre::Result;
use eyre::bail;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;
use facet::Shape;

/// Show the local registration for an Azure DevOps organization.
#[derive(Facet, Debug, Clone)]
pub struct AzureDevOpsOrganizationShowArgs {
    /// Azure DevOps organization name or URL. May come from typed pipeline input in the shell.
    #[facet(figue::positional)]
    pub organization: Option<AzureDevOpsOrganizationUrl>,
    /// Fail when the local registration has no tenant association.
    #[facet(figue::named, default)]
    pub require_tenant: bool,
}

impl AzureDevOpsOrganizationShowArgs {
    pub fn output_shape(&self) -> &'static Shape {
        TrackedAzureDevOpsOrganization::SHAPE
    }

    pub async fn invoke(&self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        let target = self
            .organization
            .as_ref()
            .ok_or_else(|| eyre!("org show requires an organization"))?;
        self.show(
            target,
            &TrackedAzureDevOpsOrganizationStore::configured(),
            executor,
        )
        .await
    }

    async fn show(
        &self,
        target: &AzureDevOpsOrganizationUrl,
        store: &TrackedAzureDevOpsOrganizationStore,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<CliOutput> {
        let scope = executor.account_scope();
        let Some(organization) = store
            .list_visible(scope)
            .await?
            .into_iter()
            .find(|tracked| &tracked.url == target)
        else {
            ensure!(scope.is_none(), "organization is unavailable in demo mode");
            bail!(
                "Azure DevOps organization '{}' is not tracked on this device",
                target,
            );
        };
        ensure!(
            !self.require_tenant || organization.tenant_id.is_some(),
            "Azure DevOps organization '{url}' has no tracked tenant. Set one with `ct az devops org add \"{url}\" --tenant <tenant-id>`",
            url = target,
        );
        Ok(CliOutput::facet(organization))
    }
}

impl CliCommand for AzureDevOpsOrganizationShowArgs {
    fn output_shape(&self) -> &'static Shape {
        AzureDevOpsOrganizationShowArgs::output_shape(self)
    }

    fn pipeline_input(&self) -> CliPipelineInput {
        if self.organization.is_some() {
            CliPipelineInput::Forbidden
        } else {
            CliPipelineInput::Required(AzureDevOpsOrganizationUrl::SHAPE)
        }
    }

    fn bind_pipeline_input(&mut self, input: &CliOutput) -> Result<()> {
        ensure!(
            self.organization.is_none(),
            "org show already has an organization argument"
        );
        let organization = input
            .peek_facet()
            .and_then(|value| {
                value.get::<AzureDevOpsOrganizationUrl>().ok().or_else(|| {
                    value
                        .innermost_peek()
                        .get::<AzureDevOpsOrganizationUrl>()
                        .ok()
                })
            })
            .ok_or_else(|| {
                eyre!("org show requires an AzureDevOpsOrganizationUrl from the pipeline")
            })?;
        self.organization = Some(organization.clone());
        Ok(())
    }

    fn invocation_plan(&self) -> Option<InvocationPlan> {
        let plan = InvocationPlan::for_operation::<Self>(&[Effect::Read], Vec::new());
        Some(match &self.organization {
            Some(organization) => plan.with_constraint(organization.clone()),
            None => plan,
        })
    }

    fn invoke<'a>(
        &'a self,
        executor: &'a CloudTerrastodonExecutor,
    ) -> ExecutionFuture<'a, CliOutput> {
        Box::pin(AzureDevOpsOrganizationShowArgs::invoke(self, executor))
    }
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsOrganizationShowArgs);

cloud_terrastodon_app::register_cli_leaf!(
    AzureDevOpsOrganizationShowArgs,
    agent_review = {
        ask_by_default: true,
        local_effects: &[Effect::Read],
        requests: &[],
        output_shape: Some(TrackedAzureDevOpsOrganization::SHAPE),
        read_only_usage: None,
    },
);

#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_cache::WorkCache;
    use cloud_terrastodon_command::CancellationToken;
    use cloud_terrastodon_execution::AnonymousAuthenticationProvider;
    use std::sync::Arc;

    #[tokio::test]
    async fn binds_a_typed_organization_and_looks_up_that_registration() -> Result<()> {
        let url: AzureDevOpsOrganizationUrl = "example".parse()?;
        let expected = TrackedAzureDevOpsOrganization {
            url: url.clone(),
            tenant_id: None,
        };
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let cache = WorkCache::temporary()?;
                let store =
                    TrackedAzureDevOpsOrganizationStore::new(cache.root().join("local-catalogue"));
                store.add(expected.clone(), &scope).await?;
                let executor = CloudTerrastodonExecutor::new(
                    cache,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                );
                let mut args = AzureDevOpsOrganizationShowArgs {
                    organization: None,
                    require_tenant: false,
                };
                args.bind_pipeline_input(&CliOutput::facet(url))?;
                let output = args
                    .show(args.organization.as_ref().unwrap(), &store, &executor)
                    .await?;
                assert_eq!(
                    output
                        .peek_facet()
                        .unwrap()
                        .get::<TrackedAzureDevOpsOrganization>()?,
                    &expected
                );
                Ok(())
            })
            .await
    }
}
