use cloud_terrastodon_app::CliCommand;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureDevOpsAuthenticationArgs;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops::AzureDevOpsProjectArgument;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemExpand;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemGetRequest;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemId;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::InvocationPlan;
use cloud_terrastodon_registry::InvocationConstraints;
use facet::Facet;
use facet::Shape;
use jiff::Timestamp;
use std::borrow::Cow;

#[derive(Debug, Clone, Facet)]
pub struct AzureDevOpsWorkItemShowArgs {
    #[facet(figue::named)]
    pub org: AzureDevOpsOrganizationUrl,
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

impl CliCommand for AzureDevOpsWorkItemShowArgs {
    fn output_shape(&self) -> &'static Shape {
        AzureDevOpsWorkItemGetRequest::REGISTERED_EXECUTABLE_REQUEST
            .descriptor()
            .output_shape
    }

    fn invocation_plan(&self) -> Option<InvocationPlan> {
        Some(InvocationPlan::for_operation::<Self>(
            &[],
            vec![AzureDevOpsWorkItemGetRequest::plan(
                &self.org,
                Some(&self.project),
                self.id,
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
            let item = AzureDevOpsWorkItemGetRequest {
                org_url: Cow::Borrowed(&self.org),
                project: Some(self.project.clone()),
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
            .execute(executor)
            .with_invalidation(self.no_cache)
            .await?;
            Ok(CliOutput::facet(item))
        })
    }
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsWorkItemShowArgs);

cloud_terrastodon_app::register_cli_leaf!(
    AzureDevOpsWorkItemShowArgs,
    agent_review = {
        ask_by_default: true,
        local_effects: &[],
        requests: &[AzureDevOpsWorkItemGetRequest::REGISTERED_EXECUTABLE_REQUEST.descriptor()],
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
    async fn work_item_show_admits_only_the_reviewed_request_scope() -> Result<()> {
        let selection = AzureDevOpsAuthSelection::PersonalAccessToken {
            account_id: "11111111-1111-1111-1111-111111111111".parse()?,
        };
        let args = AzureDevOpsWorkItemShowArgs {
            org: "fixture-org".parse()?,
            project: "Fixture project".parse()?,
            authentication: selection.into(),
            id: "42".parse()?,
            expand: AzureDevOpsWorkItemExpand::default(),
            fields: None,
            as_of: None,
            no_cache: true,
        };
        // Shell preparation merges the resolved authentication into the declared plan.
        let plan = args.invocation_plan().unwrap().with_constraints(
            &InvocationConstraints::default()
                .with(args.org.clone())
                .with(selection),
        );
        assert!(plan.is_read_only());
        let request = AzureDevOpsWorkItemGetRequest {
            org_url: Cow::Owned(args.org),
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
                for (different, binding) in [
                    (
                        AzureDevOpsWorkItemGetRequest {
                            org_url: Cow::Owned("other-org".parse()?),
                            ..request.clone()
                        },
                        "organization",
                    ),
                    (
                        AzureDevOpsWorkItemGetRequest {
                            project: Some("Other project".parse()?),
                            ..request.clone()
                        },
                        "project",
                    ),
                    (
                        AzureDevOpsWorkItemGetRequest {
                            project: None,
                            ..request.clone()
                        },
                        "project",
                    ),
                    (
                        AzureDevOpsWorkItemGetRequest {
                            id: "43".parse()?,
                            ..request.clone()
                        },
                        "work item ID",
                    ),
                    (
                        AzureDevOpsWorkItemGetRequest {
                            auth_selection: AzureDevOpsAuthSelection::PersonalAccessToken {
                                account_id: "22222222-2222-2222-2222-222222222222".parse()?,
                            },
                            ..request.clone()
                        },
                        "authentication identity",
                    ),
                ] {
                    let error = different
                        .execute(&executor)
                        .with_invalidation(true)
                        .await
                        .unwrap_err();
                    let denied = error
                        .downcast_ref::<InvocationDenied>()
                        .unwrap()
                        .to_string();
                    assert!(denied.contains(binding), "{denied}");
                    assert_eq!(provider.admissions.load(Ordering::SeqCst), 0);
                }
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
