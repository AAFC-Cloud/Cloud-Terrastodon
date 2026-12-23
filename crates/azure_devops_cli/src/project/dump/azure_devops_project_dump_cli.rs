use super::azure_devops_project_dump_payload::AzureDevOpsProjectDumpPayload;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureDevOpsAuthenticationArgs;
use cloud_terrastodon_azure_devops::AzureDevOpsGroupMembersV2Request;
use cloud_terrastodon_azure_devops::AzureDevOpsGroupsListRequest;
use cloud_terrastodon_azure_devops::AzureDevOpsGroupsListSubspace;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops::AzureDevOpsProjectArgument;
use cloud_terrastodon_azure_devops::AzureDevOpsProjectsListRequest;
use cloud_terrastodon_azure_devops::AzureDevOpsTeamsForProjectRequest;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ConcurrentIteratorExt;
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
use eyre::bail;
use facet::Facet;
use facet::Shape;
use std::borrow::Cow;
use std::num::NonZeroUsize;
use tracing::Instrument;
use tracing::info;
use tracing::info_span;

/// Azure DevOps project dump command.
#[derive(Facet, Debug, Clone)]
pub struct AzureDevOpsProjectDumpArgs {
    #[facet(flatten)]
    pub authentication: AzureDevOpsAuthenticationArgs,

    /// Azure DevOps organization name or URL.
    #[facet(figue::named, figue::alias = "org")]
    pub organization: AzureDevOpsOrganizationUrl,
    /// Project id (UUID) or project name.
    #[facet(figue::positional, proxy = String)]
    project: AzureDevOpsProjectArgument<'static>,
}

impl Operation for AzureDevOpsProjectDumpArgs {
    type Subspace = SingleActionSubspace;
    type Output = AzureDevOpsProjectDumpPayload;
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
                action_subspace_ref::<AzureDevOpsTeamsForProjectRequest<'static>>(
                    SingleActionSubspace::Default,
                ),
                action_subspace_ref::<AzureDevOpsGroupsListRequest<'static>>(
                    AzureDevOpsGroupsListSubspace::ById,
                ),
                action_subspace_ref::<AzureDevOpsGroupMembersV2Request<'static>>(
                    SingleActionSubspace::Default,
                ),
            ],
        )
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        let span = info_span!("azure_devops_project_dump", project = %self.project);
        Box::pin(
            async move {
                info!("Fetching projects");
                let auth_selection = self
                    .authentication
                    .resolve(&self.organization, &executor)
                    .await?;
                let projects = AzureDevOpsProjectsListRequest {
                    org_url: Cow::Borrowed(&self.organization),
                    auth_selection,
                }
                .execute(&executor)
                .await?;

                let Some(project) = projects.iter().find(|p| self.project.matches(p)).cloned()
                else {
                    bail!("No project found matching '{}'.", self.project);
                };

                let teams = AzureDevOpsTeamsForProjectRequest {
                    org_url: Cow::Borrowed(&self.organization),
                    auth_selection,
                    project: (project.as_ref()).into(),
                }
                .execute(&executor)
                .await?;

                let groups = AzureDevOpsGroupsListRequest {
                    org_url: Cow::Borrowed(&self.organization),
                    project: (project.as_ref()).into(),
                    auth_selection,
                }
                .execute(&executor)
                .await?;

                // Drain the complete batch before reporting an ordinary service error.
                let group_members = groups
                    .iter()
                    .map_concurrent(
                        &executor,
                        NonZeroUsize::MIN.saturating_add(3),
                        async |child, group| {
                            let members = AzureDevOpsGroupMembersV2Request {
                                org_url: Cow::Borrowed(&self.organization),
                                group_id: Cow::Borrowed(&group.descriptor),
                                auth_selection,
                            }
                            .execute(&child)
                            .await;
                            info!("Finished fetching group members");
                            eyre::Ok(members)
                        },
                    )
                    .await?
                    .into_iter()
                    .collect::<Result<Vec<_>>>()?;

                Ok(AzureDevOpsProjectDumpPayload {
                    project,
                    teams,
                    groups,
                    group_members,
                })
            }
            .instrument(span),
        )
    }
}

impl AzureDevOpsProjectDumpArgs {
    /// Stubbed invoke implementation for the `dump` command.
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.execute(executor).await?))
    }
}

async fn prepare_project_dump(
    args: &mut AzureDevOpsProjectDumpArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(&args.organization, executor)
        .await
        .wrap_err("resolving the standalone shell's Azure DevOps identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsProjectDumpArgs);

cloud_terrastodon_registry::register_operation!(AzureDevOpsProjectDumpArgs, cli);

cloud_terrastodon_app::register_cli_prepare!(AzureDevOpsProjectDumpArgs, prepare_project_dump);
