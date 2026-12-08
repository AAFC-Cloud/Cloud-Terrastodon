use cloud_terrastodon_app::CliCommand;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureDevOpsAuthenticationArgs;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops::AzureDevOpsProjectsListRequest;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::InvocationPlan;
use cloud_terrastodon_registry::InvocationConstraints;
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
    #[facet(figue::named)]
    pub org: AzureDevOpsOrganizationUrl,

    #[facet(flatten)]
    pub authentication: AzureDevOpsAuthenticationArgs,
}

impl CliCommand for AzureDevOpsProjectListArgs {
    fn output_shape(&self) -> &'static Shape {
        <AzureDevOpsProjectsListRequest as ExecutableRequest>::Output::SHAPE
    }

    fn invocation_plan(&self) -> Option<InvocationPlan> {
        Some(InvocationPlan::for_operation::<Self>(
            &[],
            vec![AzureDevOpsProjectsListRequest::plan(&self.org)],
        ))
    }

    fn prepare<'a>(
        &'a mut self,
        executor: &'a CloudTerrastodonExecutor,
    ) -> ExecutionFuture<'a, Option<InvocationConstraints>> {
        Box::pin(async move {
            self.authentication
                .pin_invocation_constraints(&self.org, executor)
                .await
                .map(Some)
        })
    }

    fn invoke<'a>(
        &'a self,
        executor: &'a CloudTerrastodonExecutor,
    ) -> ExecutionFuture<'a, CliOutput> {
        Box::pin(async move {
            let auth_selection = self.authentication.resolve(&self.org, executor).await?;
            let projects = AzureDevOpsProjectsListRequest {
                org_url: Cow::Borrowed(&self.org),
                auth_selection,
            }
            .execute(executor)
            .with_invalidation(self.no_cache)
            .await?;
            Ok(CliOutput::facet(projects))
        })
    }
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsProjectListArgs);

cloud_terrastodon_app::register_cli_leaf!(
    AzureDevOpsProjectListArgs,
    agent_review = {
        ask_by_default: true,
        local_effects: &[],
        requests: &[AzureDevOpsProjectsListRequest::REGISTERED_EXECUTABLE_REQUEST.descriptor()],
        output_shape: None,
        read_only_usage: None,
    },
);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::show::AzureDevOpsProjectShowArgs;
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
            org: "fixture-org".parse()?,
            authentication: selection.into(),
        };
        let show = AzureDevOpsProjectShowArgs {
            no_cache: true,
            org: list.org.clone(),
            authentication: selection.into(),
            project: "Example".parse()?,
        };
        let request = AzureDevOpsProjectsListRequest {
            org_url: Cow::Borrowed(&list.org),
            auth_selection: selection,
        };
        CancellationToken::new()
            .with_async_scope(async |scope| {
                for leaf in [&list as &dyn CliCommand, &show] {
                    let plan = leaf.invocation_plan().unwrap().with_constraint(selection);
                    assert!(plan.is_read_only());
                    let provider = Arc::new(TestAuthenticationProvider::offline("project-review")?);
                    let executor = CloudTerrastodonExecutor::new(
                        WorkCache::temporary()?,
                        provider.clone(),
                        scope.clone(),
                    )
                    .with_approved_invocation(plan)?;
                    for changed in [
                        AzureDevOpsProjectsListRequest {
                            org_url: Cow::Owned("other-org".parse()?),
                            ..request.clone()
                        },
                        AzureDevOpsProjectsListRequest {
                            auth_selection: AzureDevOpsAuthSelection::PersonalAccessToken {
                                account_id: "22222222-2222-2222-2222-222222222222".parse()?,
                            },
                            ..request.clone()
                        },
                    ] {
                        let error = changed
                            .execute(&executor)
                            .with_invalidation(true)
                            .await
                            .unwrap_err();
                        assert!(
                            error.downcast_ref::<InvocationDenied>().is_some(),
                            "{error:#}"
                        );
                        assert_eq!(provider.admissions.load(Ordering::SeqCst), 0);
                    }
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
                    let error = AzureDevOpsProjectListArgs {
                        no_cache: false,
                        org: "synthetic".parse()?,
                        authentication: AzureDevOpsAuthenticationArgs {
                            tenant,
                            account: None,
                            auth_source,
                        },
                    }
                    .invoke(&executor)
                    .await
                    .expect_err("invalid selection must fail before execution");
                    assert!(error.to_string().contains(expected), "{error:#}");
                }
                eyre::Ok(())
            })
            .await
    }
}
