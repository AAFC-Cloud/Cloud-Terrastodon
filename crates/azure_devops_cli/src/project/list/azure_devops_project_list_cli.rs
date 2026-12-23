use cloud_terrastodon_auth_cli::AzureDevOpsAuthenticationArgs;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops::AzureDevOpsProjectsListRequest;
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

/// Azure DevOps project-related commands.
#[derive(Facet, Debug, Clone)]
pub struct AzureDevOpsProjectListArgs {
    /// Fetch fresh data from Azure DevOps.
    #[facet(figue::named, default)]
    pub no_cache: bool,

    /// Azure DevOps organization name or URL.
    #[facet(figue::named, figue::alias = "org")]
    pub organization: AzureDevOpsOrganizationUrl,

    #[facet(flatten)]
    pub authentication: AzureDevOpsAuthenticationArgs,
}

impl Operation for AzureDevOpsProjectListArgs {
    type Subspace = SingleActionSubspace;
    type Output = <AzureDevOpsProjectsListRequest<'static> as ExecutableRequest>::Output;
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
            [
                action_subspace_ref::<AzureDevOpsProjectsListRequest<'static>>(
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
            let auth_selection = self
                .authentication
                .resolve(&self.organization, &executor)
                .await?;
            AzureDevOpsProjectsListRequest {
                org_url: Cow::Borrowed(&self.organization),
                auth_selection,
            }
            .execute(&executor)
            .with_invalidation(self.no_cache)
            .await
        })
    }
}

async fn prepare_project_list(
    args: &mut AzureDevOpsProjectListArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(&args.organization, executor)
        .await
        .wrap_err("resolving the standalone shell's Azure DevOps identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsProjectListArgs);

cloud_terrastodon_registry::register_operation!(AzureDevOpsProjectListArgs, cli);

cloud_terrastodon_app::register_cli_prepare!(AzureDevOpsProjectListArgs, prepare_project_list);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::show::AzureDevOpsProjectShowArgs;
    use cloud_terrastodon_app::CliCommand;
    use cloud_terrastodon_auth_types::AuthSource;
    use cloud_terrastodon_auth_types::AzureDevOpsAuthSelection;
    use cloud_terrastodon_cache::WorkCache;
    use cloud_terrastodon_command::CancellationToken;
    use cloud_terrastodon_execution::InvocationDenied;
    use cloud_terrastodon_execution::TestAuthenticationProvider;
    use cloud_terrastodon_execution::UnreachableAuthenticationProvider;
    use eyre::Result;
    use std::sync::Arc;
    use std::sync::atomic::Ordering;

    #[tokio::test]
    async fn project_reads_admit_only_the_reviewed_inventory_scope() -> Result<()> {
        let selection = AzureDevOpsAuthSelection::PersonalAccessToken {
            account_id: "11111111-1111-1111-1111-111111111111".parse()?,
        };
        let list = AzureDevOpsProjectListArgs {
            no_cache: true,
            organization: "fixture-org".parse()?,
            authentication: selection.into(),
        };
        let show = AzureDevOpsProjectShowArgs {
            no_cache: true,
            organization: list.organization.clone(),
            authentication: selection.into(),
            project: "Example".parse()?,
        };
        let request = AzureDevOpsProjectsListRequest {
            org_url: Cow::Borrowed(&list.organization),
            auth_selection: selection,
        };
        let undeclared = cloud_terrastodon_azure_devops::AzureDevOpsTeamsForProjectRequest {
            org_url: Cow::Borrowed(&list.organization),
            project: "Example".parse()?,
            auth_selection: selection,
        };
        CancellationToken::new()
            .with_async_scope(async |scope| {
                for leaf in [&list as &dyn CliCommand, &show] {
                    let plan = leaf.invocation_plan().unwrap();
                    assert!(plan.is_read_only());
                    let provider = Arc::new(TestAuthenticationProvider::offline("project-review")?);
                    let executor = CloudTerrastodonExecutor::new(
                        WorkCache::temporary()?,
                        provider.clone(),
                        scope.clone(),
                    )
                    .with_approved_invocation(plan)?;
                    let error = undeclared
                        .clone()
                        .execute(&executor)
                        .with_invalidation(true)
                        .await
                        .unwrap_err();
                    assert!(
                        error.downcast_ref::<InvocationDenied>().is_some(),
                        "{error:#}"
                    );
                    assert_eq!(provider.admissions.load(Ordering::SeqCst), 0);
                    let error = request.clone().execute(&executor).await.unwrap_err();
                    assert!(
                        format!("{error:#}")
                            .contains("offline test forbids credential acquisition"),
                        "{error:#}"
                    );
                }
                Ok(())
            })
            .await
    }

    #[tokio::test]
    async fn rejects_incompatible_cli_selection_before_configuration_or_provider_access()
    -> Result<()> {
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(UnreachableAuthenticationProvider),
                    scope,
                );
                for (tenant, auth_source, expected) in [
                    (
                        Some("synthetic-tenant".parse()?),
                        AuthSource::None,
                        "disabled",
                    ),
                    (
                        Some("synthetic-tenant".parse()?),
                        AuthSource::PersonalAccessToken,
                        "cannot be combined",
                    ),
                    (None, AuthSource::Browser, "explicit tenant"),
                    (None, AuthSource::AzureCli, "explicit tenant"),
                    (None, AuthSource::WorkloadIdentity, "explicit tenant"),
                ] {
                    let error = cloud_terrastodon_app::CliCommand::invoke(
                        &AzureDevOpsProjectListArgs {
                            no_cache: false,
                            organization: "synthetic".parse()?,
                            authentication: AzureDevOpsAuthenticationArgs {
                                tenant,
                                account: None,
                                auth_source,
                            },
                        },
                        &executor,
                    )
                    .await
                    .expect_err("invalid selection must fail before execution");
                    assert!(error.to_string().contains(expected), "{error:#}");
                }
                eyre::Ok(())
            })
            .await
    }
}
