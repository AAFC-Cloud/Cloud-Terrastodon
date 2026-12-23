use crate::group::group_members::find_matching_group;
use crate::group::group_members::sort_group_members;
use crate::organization::group::member::list::AzureDevOpsOrganizationGroupMemberListSubspace;
use cloud_terrastodon_auth_cli::AzureDevOpsAuthenticationArgs;
use cloud_terrastodon_azure_devops::AzureDevOpsGroupArgument;
use cloud_terrastodon_azure_devops::AzureDevOpsGroupMember;
use cloud_terrastodon_azure_devops::AzureDevOpsGroupMembersListRequest;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationGroupsListRequest;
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
use std::sync::Arc;

/// List direct members of an organization-scoped Azure DevOps Graph group (for example `"Project Collection Administrators"`).
///
/// Backed by [Graph Memberships List (7.1)](https://learn.microsoft.com/en-us/rest/api/azure/devops/graph/memberships/list?view=azure-devops-rest-7.1)
/// and [Graph Subject Lookup (7.1)](https://learn.microsoft.com/en-us/rest/api/azure/devops/graph/subject-lookup/lookup-subjects?view=azure-devops-rest-7.1).
#[derive(Facet, Debug, Clone)]
pub struct AzureDevOpsOrganizationGroupMemberListArgs {
    /// Fetch fresh data from Azure DevOps.
    #[facet(figue::named, default)]
    pub no_cache: bool,

    #[facet(flatten)]
    pub authentication: AzureDevOpsAuthenticationArgs,

    /// Azure DevOps organization name or URL.
    #[facet(figue::named, figue::alias = "org")]
    pub organization: AzureDevOpsOrganizationUrl,

    /// Group descriptor (`vssgp.*` or `aadgp.*`), display name, principal name, or origin id.
    #[facet(figue::positional, proxy = String)]
    pub group: AzureDevOpsGroupArgument,
}

impl Operation for AzureDevOpsOrganizationGroupMemberListArgs {
    type Subspace = AzureDevOpsOrganizationGroupMemberListSubspace;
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
        match &self.group {
            AzureDevOpsGroupArgument::Descriptor(_) => {
                AzureDevOpsOrganizationGroupMemberListSubspace::ByDescriptor
            }
            AzureDevOpsGroupArgument::Selector(_) => {
                AzureDevOpsOrganizationGroupMemberListSubspace::BySelector
            }
        }
    }

    fn subspace_spec(subspace: Self::Subspace) -> ActionSubspaceSpec {
        match subspace {
            AzureDevOpsOrganizationGroupMemberListSubspace::ByDescriptor => {
                ActionSubspaceSpec::new(
                    &[],
                    [action_subspace_ref::<
                        AzureDevOpsGroupMembersListRequest<'static>,
                    >(SingleActionSubspace::Default)],
                )
            }
            AzureDevOpsOrganizationGroupMemberListSubspace::BySelector => ActionSubspaceSpec::new(
                &[],
                [
                    action_subspace_ref::<AzureDevOpsOrganizationGroupsListRequest>(
                        SingleActionSubspace::Default,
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
                    let groups = AzureDevOpsOrganizationGroupsListRequest {
                        organization: self.organization.clone(),
                        authentication: auth_selection,
                    }
                    .execute(&executor)
                    .with_invalidation(self.no_cache)
                    .await?;
                    find_matching_group(
                        groups,
                        &self.group,
                        "Specify the full principal name or descriptor, or use `project group member list` with --project.",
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

async fn prepare_organization_group_member_list(
    args: &mut AzureDevOpsOrganizationGroupMemberListArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(&args.organization, executor)
        .await
        .wrap_err("resolving the standalone shell's Azure DevOps identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsOrganizationGroupMemberListArgs);

cloud_terrastodon_registry::register_operation!(AzureDevOpsOrganizationGroupMemberListArgs, cli);

cloud_terrastodon_app::register_cli_prepare!(
    AzureDevOpsOrganizationGroupMemberListArgs,
    prepare_organization_group_member_list
);

#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_app::CliCommand;
    use cloud_terrastodon_auth_types::AzureDevOpsAuthSelection;
    use cloud_terrastodon_cache::WorkCache;
    use cloud_terrastodon_command::CancellationToken;
    use cloud_terrastodon_execution::InvocationDenied;
    use cloud_terrastodon_execution::TestAuthenticationProvider;
    use std::sync::atomic::Ordering;

    #[tokio::test]
    async fn org_group_member_list_admits_group_inventory_only_for_name_selectors() -> Result<()> {
        let selection = AzureDevOpsAuthSelection::PersonalAccessToken {
            account_id: "11111111-1111-1111-1111-111111111111".parse()?,
        };
        let by_descriptor = AzureDevOpsOrganizationGroupMemberListArgs {
            no_cache: true,
            authentication: selection.into(),
            organization: "fixture-org".parse()?,
            group: "vssgp.admin-1".parse()?,
        };
        assert_eq!(
            by_descriptor.subspace(),
            AzureDevOpsOrganizationGroupMemberListSubspace::ByDescriptor
        );
        let descriptor_plan = CliCommand::invocation_plan(&by_descriptor).unwrap();
        assert!(descriptor_plan.is_read_only());
        assert_eq!(descriptor_plan.children().len(), 1);

        let by_selector = AzureDevOpsOrganizationGroupMemberListArgs {
            group: "Project Collection Administrators".parse()?,
            ..by_descriptor.clone()
        };
        assert_eq!(
            by_selector.subspace(),
            AzureDevOpsOrganizationGroupMemberListSubspace::BySelector
        );
        let selector_plan = CliCommand::invocation_plan(&by_selector).unwrap();
        assert!(selector_plan.is_read_only());
        assert_eq!(selector_plan.children().len(), 2);

        CancellationToken::new()
            .with_async_scope(async |scope| {
                let provider = Arc::new(TestAuthenticationProvider::offline("org-group-members")?);
                let executor =
                    CloudTerrastodonExecutor::new(WorkCache::temporary()?, provider.clone(), scope)
                        .with_approved_invocation(descriptor_plan)?;

                // Descriptor-only approval must reject organization group listing.
                let error = AzureDevOpsOrganizationGroupsListRequest {
                    organization: by_descriptor.organization.clone(),
                    authentication: selection,
                }
                .execute(&executor)
                .await
                .unwrap_err();
                assert!(
                    error.downcast_ref::<InvocationDenied>().is_some(),
                    "{error:#}"
                );
                assert_eq!(provider.admissions.load(Ordering::SeqCst), 0);

                // Direct membership lookup passes admission and hits the offline boundary.
                let error = AzureDevOpsGroupMembersListRequest {
                    org_url: Cow::Borrowed(&by_descriptor.organization),
                    auth_selection: selection,
                    group_id: Cow::Owned("vssgp.admin-1".parse()?),
                }
                .execute(&executor)
                .await
                .unwrap_err();
                assert!(
                    format!("{error:#}").contains("offline test forbids credential acquisition"),
                    "{error:#}"
                );
                Ok(())
            })
            .await
    }
}
