use cloud_terrastodon_auth_cli::AzureDevOpsAuthenticationArgs;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops::AzureDevOpsProjectArgument;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItem;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemExpand;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemGetRequest;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemId;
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
use jiff::Timestamp;
use std::borrow::Cow;

#[derive(Debug, Clone, Facet)]
pub struct AzureDevOpsWorkItemShowArgs {
    #[facet(figue::named, figue::alias = "org")]
    pub organization: AzureDevOpsOrganizationUrl,
    /// Project ID or name.
    #[facet(figue::named)]
    pub project: AzureDevOpsProjectArgument<'static>,
    #[facet(flatten)]
    pub authentication: AzureDevOpsAuthenticationArgs,
    /// Work item ID.
    #[facet(figue::positional)]
    pub id: AzureDevOpsWorkItemId,
    /// Response expansion (all includes fields and relations).
    #[facet(figue::named, default)]
    pub expand: AzureDevOpsWorkItemExpand,
    /// Comma-separated field reference names.
    #[facet(figue::named)]
    pub fields: Option<String>,
    /// Read a historical snapshot at this UTC timestamp.
    #[facet(figue::named)]
    pub as_of: Option<Timestamp>,
    /// Refresh cached reads for this work item.
    #[facet(figue::named, default)]
    pub no_cache: bool,
}

impl Operation for AzureDevOpsWorkItemShowArgs {
    type Subspace = SingleActionSubspace;
    type Output = AzureDevOpsWorkItem;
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
                action_subspace_ref::<AzureDevOpsWorkItemGetRequest<'static>>(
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
            AzureDevOpsWorkItemGetRequest {
                org_url: Cow::Borrowed(&self.organization),
                project: Some(self.project),
                auth_selection,
                id: self.id,
                expand: self.expand,
                fields: self
                    .fields
                    .as_deref()
                    .map(|fields| {
                        fields
                            .split(',')
                            .map(|field| field.trim().to_owned())
                            .collect()
                    })
                    .unwrap_or_default(),
                as_of: self.as_of,
            }
            .execute(&executor)
            .with_invalidation(self.no_cache)
            .await
        })
    }
}

async fn prepare_work_item_show(
    args: &mut AzureDevOpsWorkItemShowArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(&args.organization, executor)
        .await
        .wrap_err("resolving the standalone shell's Azure DevOps identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsWorkItemShowArgs);

cloud_terrastodon_registry::register_operation!(AzureDevOpsWorkItemShowArgs, cli);

cloud_terrastodon_app::register_cli_prepare!(AzureDevOpsWorkItemShowArgs, prepare_work_item_show);

#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_app::CliCommand;
    use cloud_terrastodon_auth_types::AzureDevOpsAuthSelection;
    use cloud_terrastodon_cache::WorkCache;
    use cloud_terrastodon_command::CancellationToken;
    use cloud_terrastodon_execution::InvocationDenied;
    use cloud_terrastodon_execution::TestAuthenticationProvider;
    use std::sync::Arc;
    use std::sync::atomic::Ordering;

    #[tokio::test]
    async fn work_item_show_admits_only_the_reviewed_request_scope() -> Result<()> {
        let selection = AzureDevOpsAuthSelection::PersonalAccessToken {
            account_id: "11111111-1111-1111-1111-111111111111".parse()?,
        };
        let args = AzureDevOpsWorkItemShowArgs {
            organization: "fixture-org".parse()?,
            project: "Fixture project".parse()?,
            authentication: selection.into(),
            id: "42".parse()?,
            expand: AzureDevOpsWorkItemExpand::default(),
            fields: None,
            as_of: None,
            no_cache: true,
        };
        let plan = CliCommand::invocation_plan(&args).unwrap();
        assert!(plan.is_read_only());
        let undeclared = cloud_terrastodon_azure_devops::AzureDevOpsProjectsListRequest {
            org_url: Cow::Owned(args.organization.clone()),
            auth_selection: selection,
        };
        let request = AzureDevOpsWorkItemGetRequest {
            org_url: Cow::Owned(args.organization),
            project: Some(args.project),
            auth_selection: selection,
            id: args.id,
            expand: args.expand,
            fields: Vec::new(),
            as_of: None,
        };
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let provider = Arc::new(TestAuthenticationProvider::offline("work-item-approval")?);
                let executor =
                    CloudTerrastodonExecutor::new(WorkCache::temporary()?, provider.clone(), scope)
                        .with_approved_invocation(plan)?;
                let error = undeclared
                    .execute(&executor)
                    .with_invalidation(true)
                    .await
                    .unwrap_err();
                let denied = error
                    .downcast_ref::<InvocationDenied>()
                    .unwrap()
                    .to_string();
                assert!(denied.contains("Undeclared child call"), "{denied}");
                assert_eq!(provider.admissions.load(Ordering::SeqCst), 0);
                let error = request.execute(&executor).await.unwrap_err();
                assert!(
                    format!("{error:#}").contains("offline test forbids credential acquisition"),
                    "{error:#}"
                );
                assert!(provider.admissions.load(Ordering::SeqCst) > 0);
                Ok(())
            })
            .await
    }
}
