use cloud_terrastodon_app::CliCommand;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureDevOpsAuthenticationArgs;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops::AzureDevOpsProjectArgument;
use cloud_terrastodon_azure_devops::AzureDevOpsTeamsForProjectRequest;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::InvocationPlan;
use cloud_terrastodon_registry::InvocationConstraints;
use facet::Facet;
use facet::Shape;
use std::borrow::Cow;

/// List Azure DevOps teams in a project.
#[derive(Facet, Debug, Clone)]
pub struct AzureDevOpsTeamListArgs {
    /// Fetch fresh data from Azure DevOps.
    #[facet(figue::named, default)]
    pub no_cache: bool,

    #[facet(flatten)]
    pub authentication: AzureDevOpsAuthenticationArgs,

    /// Azure DevOps organization name or URL.
    #[facet(figue::named)]
    pub org: AzureDevOpsOrganizationUrl,
    /// Project id or project name.
    #[facet(figue::named, proxy = String)]
    pub project: AzureDevOpsProjectArgument<'static>,
}

impl CliCommand for AzureDevOpsTeamListArgs {
    fn output_shape(&self) -> &'static Shape {
        <AzureDevOpsTeamsForProjectRequest as ExecutableRequest>::Output::SHAPE
    }

    fn invocation_plan(&self) -> Option<InvocationPlan> {
        Some(InvocationPlan::for_operation::<Self>(
            &[],
            vec![AzureDevOpsTeamsForProjectRequest::plan(
                &self.org,
                &self.project,
            )],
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
            let teams = AzureDevOpsTeamsForProjectRequest {
                org_url: Cow::Borrowed(&self.org),
                auth_selection,
                project: self.project.clone(),
            }
            .execute(executor)
            .with_invalidation(self.no_cache)
            .await?;
            Ok(CliOutput::facet(teams))
        })
    }
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsTeamListArgs);

cloud_terrastodon_app::register_cli_leaf!(
    AzureDevOpsTeamListArgs,
    agent_review = {
        ask_by_default: true,
        local_effects: &[],
        requests: &[AzureDevOpsTeamsForProjectRequest::REGISTERED_EXECUTABLE_REQUEST.descriptor()],
        output_shape: None,
        read_only_usage: None,
    },
);

#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_auth_types::AzureDevOpsAuthSelection;
    use cloud_terrastodon_cache::WorkCache;
    use cloud_terrastodon_command::CancellationToken;
    use cloud_terrastodon_execution::InvocationDenied;
    use cloud_terrastodon_execution::TestAuthenticationProvider;
    use eyre::Result;
    use std::sync::Arc;
    use std::sync::atomic::Ordering;

    #[tokio::test]
    async fn team_list_admits_only_the_reviewed_project_scope() -> Result<()> {
        let selection = AzureDevOpsAuthSelection::PersonalAccessToken {
            account_id: "11111111-1111-1111-1111-111111111111".parse()?,
        };
        let args = AzureDevOpsTeamListArgs {
            no_cache: true,
            authentication: selection.into(),
            org: "fixture-org".parse()?,
            project: "Fixture project".parse()?,
        };
        let plan = args.invocation_plan().unwrap().with_constraint(selection);
        assert!(plan.is_read_only());
        let request = AzureDevOpsTeamsForProjectRequest {
            org_url: Cow::Borrowed(&args.org),
            project: args.project,
            auth_selection: selection,
        };
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let provider = Arc::new(TestAuthenticationProvider::offline("team-review")?);
                let executor =
                    CloudTerrastodonExecutor::new(WorkCache::temporary()?, provider.clone(), scope)
                        .with_approved_invocation(plan)?;
                for changed in [
                    AzureDevOpsTeamsForProjectRequest {
                        org_url: Cow::Owned("other-org".parse()?),
                        ..request.clone()
                    },
                    AzureDevOpsTeamsForProjectRequest {
                        project: "Other project".parse()?,
                        ..request.clone()
                    },
                    AzureDevOpsTeamsForProjectRequest {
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
                let error = request.execute(&executor).await.unwrap_err();
                assert!(
                    format!("{error:#}").contains("offline test forbids credential acquisition"),
                    "{error:#}"
                );
                Ok(())
            })
            .await
    }
}
