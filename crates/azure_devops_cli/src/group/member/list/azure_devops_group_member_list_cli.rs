use crate::group::group_members::find_matching_group;
use crate::group::group_members::sort_group_members;
use crate::group::member::list::AzureDevOpsGroupMemberListSubspace;
use cloud_terrastodon_auth_cli::AzureDevOpsAuthenticationArgs;
use cloud_terrastodon_azure_devops::AzureDevOpsGroupArgument;
use cloud_terrastodon_azure_devops::AzureDevOpsGroupMember;
use cloud_terrastodon_azure_devops::AzureDevOpsGroupMembersListRequest;
use cloud_terrastodon_azure_devops::AzureDevOpsGroupsListRequest;
use cloud_terrastodon_azure_devops::AzureDevOpsGroupsListSubspace;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops::AzureDevOpsProjectArgument;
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

/// List direct members of a project-scoped Azure DevOps Graph group.
///
/// Backed by [Graph Memberships List (7.1)](https://learn.microsoft.com/en-us/rest/api/azure/devops/graph/memberships/list?view=azure-devops-rest-7.1)
/// and [Graph Subject Lookup (7.1)](https://learn.microsoft.com/en-us/rest/api/azure/devops/graph/subject-lookup/lookup-subjects?view=azure-devops-rest-7.1).
#[derive(Facet, Debug, Clone)]
pub struct AzureDevOpsGroupMemberListArgs {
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

    /// Group descriptor (`vssgp.*` or `aadgp.*`), display name, principal name, or origin id.
    #[facet(figue::positional, proxy = String)]
    pub group: AzureDevOpsGroupArgument,
}

impl Operation for AzureDevOpsGroupMemberListArgs {
    type Subspace = AzureDevOpsGroupMemberListSubspace;
    type Error = eyre::Report;
    type Output = Vec<Arc<AzureDevOpsGroupMember>>;

    const OPERATION_SHAPE: &'static Shape = Self::SHAPE;

    fn inspect_arguments<F, R>(&self, inspect: F) -> R
    where
        F: FnOnce(Peek<'_, '_>) -> R,
    {
        inspect(Peek::new(self))
    }

    fn subspace(&self) -> Self::Subspace {
        match (&self.group, &self.project) {
            (AzureDevOpsGroupArgument::Descriptor(_), _) => {
                AzureDevOpsGroupMemberListSubspace::ByDescriptor
            }
            (AzureDevOpsGroupArgument::Selector(_), AzureDevOpsProjectArgument::Id(_)) => {
                AzureDevOpsGroupMemberListSubspace::ByProjectId
            }
            (AzureDevOpsGroupArgument::Selector(_), AzureDevOpsProjectArgument::Name(_)) => {
                AzureDevOpsGroupMemberListSubspace::ByProjectName
            }
        }
    }

    fn subspace_spec(subspace: Self::Subspace) -> ActionSubspaceSpec {
        match subspace {
            AzureDevOpsGroupMemberListSubspace::ByDescriptor => ActionSubspaceSpec::new(
                &[],
                [action_subspace_ref::<
                    AzureDevOpsGroupMembersListRequest<'static>,
                >(SingleActionSubspace::Default)],
            ),
            AzureDevOpsGroupMemberListSubspace::ByProjectId => ActionSubspaceSpec::new(
                &[],
                [
                    action_subspace_ref::<AzureDevOpsGroupsListRequest<'static>>(
                        AzureDevOpsGroupsListSubspace::ById,
                    ),
                    action_subspace_ref::<AzureDevOpsGroupMembersListRequest<'static>>(
                        SingleActionSubspace::Default,
                    ),
                ],
            ),
            AzureDevOpsGroupMemberListSubspace::ByProjectName => ActionSubspaceSpec::new(
                &[],
                [
                    action_subspace_ref::<AzureDevOpsGroupsListRequest<'static>>(
                        AzureDevOpsGroupsListSubspace::ByName,
                    ),
                    action_subspace_ref::<AzureDevOpsGroupMembersListRequest<'static>>(
                        SingleActionSubspace::Default,
                    ),
                ],
            ),
        }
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
            let descriptor = match &self.group {
                AzureDevOpsGroupArgument::Descriptor(descriptor) => descriptor.clone(),
                AzureDevOpsGroupArgument::Selector(_) => {
                    let groups = AzureDevOpsGroupsListRequest {
                        org_url: Cow::Borrowed(&self.organization),
                        project: self.project,
                        auth_selection,
                    }
                    .execute(&executor)
                    .with_invalidation(self.no_cache)
                    .await?;
                    find_matching_group(
                        groups,
                        &self.group,
                        "Specify the group principal name or descriptor.",
                    )?
                    .descriptor
                    .clone()
                }
            };
            let members = AzureDevOpsGroupMembersListRequest {
                org_url: Cow::Borrowed(&self.organization),
                auth_selection,
                group_id: Cow::Owned(descriptor),
            }
            .execute(&executor)
            .with_invalidation(self.no_cache)
            .await?;
            Ok(sort_group_members(members))
        })
    }
}

async fn prepare_group_member_list(
    args: &mut AzureDevOpsGroupMemberListArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(&args.organization, executor)
        .await
        .wrap_err("resolving the standalone shell's Azure DevOps identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsGroupMemberListArgs);

cloud_terrastodon_registry::register_operation!(AzureDevOpsGroupMemberListArgs, cli);

cloud_terrastodon_app::register_cli_prepare!(
    AzureDevOpsGroupMemberListArgs,
    prepare_group_member_list
);

#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_app::CliCommand;
    use cloud_terrastodon_auth_types::AzureDevOpsAuthSelection;

    #[test]
    fn project_group_member_list_declares_minimal_subspace_children() -> Result<()> {
        let selection = AzureDevOpsAuthSelection::PersonalAccessToken {
            account_id: "11111111-1111-1111-1111-111111111111".parse()?,
        };
        let by_descriptor = AzureDevOpsGroupMemberListArgs {
            no_cache: false,
            authentication: selection.into(),
            organization: "fixture-org".parse()?,
            project: "Fixture project".parse()?,
            group: "vssgp.contributors".parse()?,
        };
        assert_eq!(
            by_descriptor.subspace(),
            AzureDevOpsGroupMemberListSubspace::ByDescriptor
        );
        let descriptor_plan = CliCommand::invocation_plan(&by_descriptor).unwrap();
        assert!(descriptor_plan.is_read_only());
        assert_eq!(descriptor_plan.children().len(), 1);

        let by_project_id = AzureDevOpsGroupMemberListArgs {
            project: "22222222-2222-2222-2222-222222222222".parse()?,
            group: "Contributors".parse()?,
            ..by_descriptor.clone()
        };
        assert_eq!(
            by_project_id.subspace(),
            AzureDevOpsGroupMemberListSubspace::ByProjectId
        );
        let id_plan = CliCommand::invocation_plan(&by_project_id).unwrap();
        assert_eq!(id_plan.children().len(), 2);
        assert!(id_plan.children()[0].children().is_empty());

        let by_project_name = AzureDevOpsGroupMemberListArgs {
            group: "Contributors".parse()?,
            ..by_descriptor
        };
        assert_eq!(
            by_project_name.subspace(),
            AzureDevOpsGroupMemberListSubspace::ByProjectName
        );
        let name_plan = CliCommand::invocation_plan(&by_project_name).unwrap();
        assert_eq!(name_plan.children().len(), 2);
        assert_eq!(name_plan.children()[0].children().len(), 1);
        Ok(())
    }
}
