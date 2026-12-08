use cloud_terrastodon_auth_cli::AzureDevOpsAuthenticationArgs;
use cloud_terrastodon_azure_devops::AzureDevOpsGroupsListRequest;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops::AzureDevOpsProjectArgument;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::InvocationDescription;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_registry::InvocationConstraints;
use facet::Facet;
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
    #[facet(figue::named)]
    pub org: AzureDevOpsOrganizationUrl,
    /// Project id or project name.
    #[facet(figue::named, proxy = String)]
    pub project: AzureDevOpsProjectArgument<'static>,
}

impl Operation for &AzureDevOpsGroupListArgs {
    type Arguments<'a> = AzureDevOpsGroupListArgs;
    type DescribableArguments<'a> = &'a AzureDevOpsGroupListArgs;
    type Error = eyre::Report;
    type Output = <AzureDevOpsGroupsListRequest<'static> as Operation>::Output;

    fn arguments(&self) -> &Self::Arguments<'_> {
        self
    }

    fn describable_arguments<'a>(args: &'a Self::Arguments<'a>) -> Self::DescribableArguments<'a> {
        args
    }

    fn describe(args: Option<Self::DescribableArguments<'_>>) -> InvocationDescription {
        InvocationDescription::for_operation::<Self::Arguments<'_>>(
            &[],
            [AzureDevOpsGroupsListRequest::describe(
                args.map(|args| (&args.org, &args.project, None)),
            )],
        )
    }

    fn bind<'a>(
        args: &'a mut Self::Arguments<'_>,
        executor: &'a CloudTerrastodonExecutor,
    ) -> ExecutionFuture<'a, Option<InvocationConstraints>> {
        Box::pin(async move {
            args.authentication
                .pin_invocation_constraints(&args.org, executor)
                .await
                .map(Some)
        })
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            let auth_selection = self.authentication.resolve(&self.org, &executor).await?;
            AzureDevOpsGroupsListRequest {
                org_url: Cow::Borrowed(&self.org),
                auth_selection,
                project: self.project.as_borrowed(),
            }
            .execute(&executor)
            .with_invalidation(self.no_cache)
            .await
        })
    }
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsGroupListArgs);

cloud_terrastodon_registry::register_operation!(
    AzureDevOpsGroupListArgs,
    cli {
        ask_by_default: true,
        read_only_usage: None,
    },
);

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
                for (project, changed_project, inventory_reads) in
                    [(&id, &name, 0), (&name, &id, 1)]
                {
                    let args = AzureDevOpsGroupListArgs {
                        no_cache: true,
                        authentication: selection.into(),
                        org: "fixture-org".parse()?,
                        project: project.clone(),
                    };
                    let plan = args.invocation_plan().unwrap().with_constraint(selection);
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
                    let error = AzureDevOpsGroupsListRequest {
                        org_url: Cow::Borrowed(&args.org),
                        project: changed_project.clone(),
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

                    // The name form must admit the organization-wide inventory
                    // without imposing the group's project selector on that child.
                    let error = AzureDevOpsGroupsListRequest {
                        org_url: Cow::Borrowed(&args.org),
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
