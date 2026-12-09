use cloud_terrastodon_auth_cli::AzureDevOpsAuthenticationArgs;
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
use eyre::Result;
use facet::Facet;
use facet::Shape;
use std::borrow::Cow;

/// List Azure DevOps groups in a project.
#[derive(Facet, Debug, Clone)]
pub struct AzureDevOpsGroupListArgs {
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

impl Operation for AzureDevOpsGroupListArgs {
    type Subspace = AzureDevOpsGroupsListSubspace;
    type Error = eyre::Report;
    type Output = <AzureDevOpsGroupsListRequest<'static> as Operation>::Output;

    const OPERATION_SHAPE: &'static Shape = Self::SHAPE;

    fn inspect_arguments<F, R>(&self, inspect: F) -> R
    where
        F: FnOnce(Peek<'_, '_>) -> R,
    {
        inspect(Peek::new(self))
    }

    fn subspace(&self) -> Self::Subspace {
        match &self.project {
            AzureDevOpsProjectArgument::Id(_) => AzureDevOpsGroupsListSubspace::ById,
            AzureDevOpsProjectArgument::Name(_) => AzureDevOpsGroupsListSubspace::ByName,
        }
    }

    fn subspace_spec(subspace: Self::Subspace) -> ActionSubspaceSpec {
        ActionSubspaceSpec::new(
            &[],
            [action_subspace_ref::<AzureDevOpsGroupsListRequest<'static>>(
                subspace,
            )],
        )
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            let auth_selection = self.authentication.resolve(&self.organization, &executor).await?;
            AzureDevOpsGroupsListRequest {
                org_url: Cow::Borrowed(&self.organization),
                auth_selection,
                project: self.project.as_borrowed(),
            }
            .execute(&executor)
            .with_invalidation(self.no_cache)
            .await
        })
    }
}

async fn prepare_group_list(
    args: &mut AzureDevOpsGroupListArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(&args.organization, executor)
        .await
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsGroupListArgs);

cloud_terrastodon_registry::register_operation!(
    AzureDevOpsGroupListArgs,
    cli {
        ask_by_default: true,
    },
);

cloud_terrastodon_app::register_cli_prepare!(AzureDevOpsGroupListArgs, prepare_group_list);

#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_app::CliCommand;
    use cloud_terrastodon_app::RegisteredCliLeaf;
    use cloud_terrastodon_auth_types::AzureDevOpsAuthSelection;
    use cloud_terrastodon_cache::WorkCache;
    use cloud_terrastodon_command::CancellationToken;
    use cloud_terrastodon_execution::InvocationDenied;
    use cloud_terrastodon_execution::TestAuthenticationProvider;
    use cloud_terrastodon_registry::Effect;
    use eyre::Result;
    use std::sync::Arc;
    use std::sync::atomic::Ordering;

    #[tokio::test]
    async fn group_list_admits_inventory_resolution_only_for_project_names() -> Result<()> {
        let registration =
            RegisteredCliLeaf::agent_review_for_shape(AzureDevOpsGroupListArgs::SHAPE)?
                .expect("group list is registered for agent review");
        assert_eq!(registration.effects().collect::<Vec<_>>(), [Effect::Read]);
        let sdk_descriptor =
            AzureDevOpsGroupsListRequest::REGISTERED_EXECUTABLE_REQUEST.descriptor();
        assert_eq!(sdk_descriptor.effects(), &[Effect::Read]);
        assert!(
            registration
                .output_shape
                .unwrap()
                .is_shape(sdk_descriptor.output_shape)
        );

        let id: AzureDevOpsProjectArgument<'static> =
            "11111111-1111-1111-1111-111111111111".parse()?;
        let name: AzureDevOpsProjectArgument<'static> = "Fixture project".parse()?;
        let selection = AzureDevOpsAuthSelection::PersonalAccessToken {
            account_id: "22222222-2222-2222-2222-222222222222".parse()?,
        };
        CancellationToken::new()
            .with_async_scope(async |scope| {
                for (project, other_subspace_project, inventory_reads) in
                    [(&id, &name, 0), (&name, &id, 1)]
                {
                    let args = AzureDevOpsGroupListArgs {
                        no_cache: true,
                        authentication: selection.into(),
                        organization: "fixture-org".parse()?,
                        project: project.clone(),
                    };
                    let plan = CliCommand::invocation_plan(&args).unwrap();
                    assert!(plan.is_read_only());
                    let [groups] = plan.children() else {
                        panic!("group list should declare one SDK request")
                    };
                    assert_eq!(groups.children().len(), inventory_reads);

                    let provider = Arc::new(TestAuthenticationProvider::offline("group-review")?);
                    let executor = CloudTerrastodonExecutor::new(
                        WorkCache::temporary()?,
                        provider.clone(),
                        scope.clone(),
                    )
                    .with_approved_invocation(plan)?;

                    // Switching from the approved subspace (e.g. ById -> ByName) must be denied.
                    let error = AzureDevOpsGroupsListRequest {
                        org_url: Cow::Borrowed(&args.organization),
                        project: other_subspace_project.clone(),
                        auth_selection: selection,
                    }
                    .execute(&executor)
                    .with_invalidation(true)
                    .await
                    .unwrap_err();
                    assert!(
                        error.downcast_ref::<InvocationDenied>().is_some(),
                        "{error:#}"
                    );
                    assert_eq!(provider.admissions.load(Ordering::SeqCst), 0);

                    // Executing in the approved subspace passes admission and hits the offline boundary.
                    let error = AzureDevOpsGroupsListRequest {
                        org_url: Cow::Borrowed(&args.organization),
                        project: args.project,
                        auth_selection: selection,
                    }
                    .execute(&executor)
                    .await
                    .unwrap_err();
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
}
