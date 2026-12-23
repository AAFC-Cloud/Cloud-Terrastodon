use cloud_terrastodon_auth_cli::AzureDevOpsAuthenticationArgs;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops::AzureDevOpsProjectArgument;
use cloud_terrastodon_azure_devops::AzureDevOpsTeam;
use cloud_terrastodon_azure_devops::AzureDevOpsTeamsForProjectRequest;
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
use std::sync::Arc;

/// List Azure DevOps teams in a project.
#[derive(Facet, Debug, Clone)]
pub struct AzureDevOpsTeamListArgs {
    /// Fetch fresh data from Azure DevOps.
    #[facet(figue::named, default)]
    pub no_cache: bool,

    #[facet(flatten)]
    pub authentication: AzureDevOpsAuthenticationArgs,

    /// Azure DevOps organization name or URL.
    #[facet(figue::named, figue::alias = "org")]
    pub organization: AzureDevOpsOrganizationUrl,
    /// Project id or project name.
    #[facet(figue::named, proxy = String)]
    pub project: AzureDevOpsProjectArgument<'static>,
}

impl Operation for AzureDevOpsTeamListArgs {
    type Subspace = SingleActionSubspace;
    type Output = Vec<Arc<AzureDevOpsTeam>>;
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
                AzureDevOpsTeamsForProjectRequest<'static>,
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
            AzureDevOpsTeamsForProjectRequest {
                org_url: Cow::Borrowed(&self.organization),
                auth_selection,
                project: self.project,
            }
            .execute(&executor)
            .with_invalidation(self.no_cache)
            .await
        })
    }
}

async fn prepare_team_list(
    args: &mut AzureDevOpsTeamListArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(&args.organization, executor)
        .await
        .wrap_err("resolving the standalone shell's Azure DevOps identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsTeamListArgs);

cloud_terrastodon_registry::register_operation!(AzureDevOpsTeamListArgs, cli);

cloud_terrastodon_app::register_cli_prepare!(AzureDevOpsTeamListArgs, prepare_team_list);

#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_app::CliCommand;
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
            organization: "fixture-org".parse()?,
            project: "Fixture project".parse()?,
        };
        let plan = CliCommand::invocation_plan(&args).unwrap();
        assert!(plan.is_read_only());
        let request = AzureDevOpsTeamsForProjectRequest {
            org_url: Cow::Borrowed(&args.organization),
            project: args.project,
            auth_selection: selection,
        };
        let undeclared = cloud_terrastodon_azure_devops::AzureDevOpsProjectsListRequest {
            org_url: Cow::Borrowed(&args.organization),
            auth_selection: selection,
        };
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let provider = Arc::new(TestAuthenticationProvider::offline("team-review")?);
                let executor =
                    CloudTerrastodonExecutor::new(WorkCache::temporary()?, provider.clone(), scope)
                        .with_approved_invocation(plan)?;
                let error = undeclared
                    .execute(&executor)
                    .with_invalidation(true)
                    .await
                    .unwrap_err();
                assert!(
                    error.downcast_ref::<InvocationDenied>().is_some(),
                    "{error:#}"
                );
                assert_eq!(provider.admissions.load(Ordering::SeqCst), 0);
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
