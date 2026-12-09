use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureDevOpsAuthenticationArgs;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops::AzureDevOpsProjectArgument;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItem;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemEdits;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemId;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemUpdateRequest;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_execution::ResolvedAuthenticationScope;
use cloud_terrastodon_execution::action_subspace_ref;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::SingleActionSubspace;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use facet::Facet;
use facet::Shape;
use std::borrow::Cow;

#[derive(Debug, Clone, Facet)]
pub struct AzureDevOpsWorkItemUpdateArgs {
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
    /// JSON Patch array, or @file. Use on its own instead of field flags.
    #[facet(figue::named)]
    pub patch: Option<String>,
    /// Set the work item title.
    #[facet(figue::named)]
    pub title: Option<String>,
    /// Set the description in its existing format. An empty value clears it.
    #[facet(figue::named)]
    pub description: Option<String>,
    /// Set the workflow state.
    #[facet(figue::named)]
    pub state: Option<String>,
    /// Ask the server to validate without saving changes.
    #[facet(figue::named, default)]
    pub validate_only: bool,
    /// Do not fire any notifications for this change.
    #[facet(figue::named, default)]
    pub suppress_notifications: bool,
    /// Require this revision before updating the work item.
    #[facet(figue::named)]
    pub if_rev: Option<i32>,
}

impl Operation for AzureDevOpsWorkItemUpdateArgs {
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
            &[Effect::Read],
            [action_subspace_ref::<AzureDevOpsWorkItemUpdateRequest<'static>,>(SingleActionSubspace::Default)],
        )
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            let edits = AzureDevOpsWorkItemEdits {
                title: self.title,
                description: self.description,
                state: self.state,
                ..Default::default()
            };
            let patch = match self.patch {
                Some(patch) => {
                    ensure!(
                        edits == AzureDevOpsWorkItemEdits::default(),
                        "Use --patch or the field flags --title, --description, and --state"
                    );
                    let body = cloud_terrastodon_rest::read_optional_body(Some(patch))
                        .await?
                        .ok_or_else(|| eyre::eyre!("Missing JSON input"))?;
                    facet_json::from_str(&body).wrap_err("Invalid JSON input")?
                }
                None => {
                    ensure!(
                        edits != AzureDevOpsWorkItemEdits::default(),
                        "Specify --patch or at least one of --title, --description, and --state"
                    );
                    edits.into_patch()?
                }
            };
            let auth_selection = self
                .authentication
                .resolve(&self.organization, &executor)
                .await?;
            AzureDevOpsWorkItemUpdateRequest {
                org_url: Cow::Owned(self.organization),
                project: Some(self.project),
                auth_selection,
                id: self.id,
                patch,
                validate_only: self.validate_only,
                suppress_notifications: self.suppress_notifications,
                if_rev: self.if_rev,
            }
            .execute(&executor)
            .await
        })
    }
}

impl AzureDevOpsWorkItemUpdateArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.execute(executor).await?))
    }
}

async fn prepare_work_item_update(
    args: &mut AzureDevOpsWorkItemUpdateArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(&args.organization, executor)
        .await
        .wrap_err("resolving the standalone shell's Azure DevOps identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsWorkItemUpdateArgs);

cloud_terrastodon_registry::register_operation!(
    AzureDevOpsWorkItemUpdateArgs,
    cli {
        ask_by_default: true,
    },
);

cloud_terrastodon_app::register_cli_prepare!(
    AzureDevOpsWorkItemUpdateArgs,
    prepare_work_item_update
);
