use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureDevOpsAuthenticationArgs;
use cloud_terrastodon_azure_devops::AzureDevOpsAgentPackage;
use cloud_terrastodon_azure_devops::AzureDevOpsAgentPackagesRequest;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_execution::ResolvedAuthenticationScope;
use cloud_terrastodon_execution::action_subspace_ref;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::SingleActionSubspace;
use eyre::Result;
use eyre::WrapErr;
use facet::Facet;
use facet::Shape;
use std::borrow::Cow;
use std::collections::HashMap;

/// Show the newest Azure DevOps agent package by `createdOn`, for each `platform`.
#[derive(Facet, Debug, Clone)]
pub struct AzureDevOpsAgentPackageShowNewestArgs {
    #[facet(flatten)]
    pub authentication: AzureDevOpsAuthenticationArgs,

    /// Azure DevOps organization name or URL.
    #[facet(figue::named, figue::alias = "org")]
    pub organization: AzureDevOpsOrganizationUrl,
}

impl Operation for AzureDevOpsAgentPackageShowNewestArgs {
    type Subspace = SingleActionSubspace;
    type Output = Vec<AzureDevOpsAgentPackage>;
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
            &[],
            [action_subspace_ref::<
                AzureDevOpsAgentPackagesRequest<'static>,
            >(SingleActionSubspace::Default)],
        )
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            let auth_selection = self
                .authentication
                .resolve(&self.organization, &executor)
                .await?;
            let pkgs = AzureDevOpsAgentPackagesRequest {
                org_url: Cow::Borrowed(&self.organization),
                auth_selection,
            }
            .execute(&executor)
            .await?;

            // Group by platform and keep the package with the most recent created_on per platform
            let mut newest_by_platform: HashMap<&str, &AzureDevOpsAgentPackage> = HashMap::new();
            for pkg in pkgs.iter() {
                use std::collections::hash_map::Entry;
                match newest_by_platform.entry(&pkg.platform) {
                    Entry::Vacant(e) => {
                        e.insert(pkg);
                    }
                    Entry::Occupied(mut o) => {
                        if pkg.created_on > o.get().created_on {
                            o.insert(pkg);
                        }
                    }
                }
            }

            let mut result: Vec<_> = newest_by_platform.into_values().cloned().collect();
            // deterministic order
            result.sort_by(|a, b| a.platform.cmp(&b.platform));

            Ok(result)
        })
    }
}

impl AzureDevOpsAgentPackageShowNewestArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.execute(executor).await?))
    }
}

async fn prepare_azure_devops_agent_package_show_newest(
    args: &mut AzureDevOpsAgentPackageShowNewestArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(&args.organization, executor)
        .await
        .wrap_err("resolving the standalone shell's Azure DevOps identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsAgentPackageShowNewestArgs);

cloud_terrastodon_registry::register_operation!(AzureDevOpsAgentPackageShowNewestArgs, cli);

cloud_terrastodon_app::register_cli_prepare!(
    AzureDevOpsAgentPackageShowNewestArgs,
    prepare_azure_devops_agent_package_show_newest
);
