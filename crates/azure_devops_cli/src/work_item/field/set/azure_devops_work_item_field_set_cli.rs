use crate::work_item::field::show::AzureDevOpsWorkItemFieldShowArgs;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_azure_devops::AzureDevOpsJsonPatch;
use cloud_terrastodon_azure_devops::AzureDevOpsJsonPatchOperation;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItem;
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
use facet::Facet;
use facet::Shape;
use std::borrow::Cow;

#[derive(Debug, Clone, Facet)]
pub struct AzureDevOpsWorkItemFieldSetArgs {
    #[facet(flatten)]
    pub field: AzureDevOpsWorkItemFieldShowArgs,
    /// JSON value (quote JSON strings), or @file.
    #[facet(figue::named)]
    pub value: String,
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

impl Operation for AzureDevOpsWorkItemFieldSetArgs {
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
            let patch = AzureDevOpsJsonPatch::try_from(vec![AzureDevOpsJsonPatchOperation::Add {
                path: format!(
                    "/fields/{}",
                    self.field.field.replace('~', "~0").replace('/', "~1")
                ),
                value: {
                    let body = cloud_terrastodon_rest::read_optional_body(Some(self.value))
                        .await?
                        .ok_or_else(|| eyre::eyre!("Missing JSON input"))?;
                    facet_json::from_str(&body).wrap_err("Invalid JSON input")?
                },
            }])?;
            let auth_selection = self
                .field
                .authentication
                .resolve(&self.field.organization, &executor)
                .await?;
            AzureDevOpsWorkItemUpdateRequest {
                org_url: Cow::Owned(self.field.organization),
                project: Some(self.field.project),
                auth_selection,
                id: self.field.id,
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

impl AzureDevOpsWorkItemFieldSetArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.execute(executor).await?))
    }
}

async fn prepare_work_item_field_set(
    args: &mut AzureDevOpsWorkItemFieldSetArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.field
        .authentication
        .pin_authentication_scope(&args.field.organization, executor)
        .await
        .wrap_err("resolving the standalone shell's Azure DevOps identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsWorkItemFieldSetArgs);

cloud_terrastodon_registry::register_operation!(
    AzureDevOpsWorkItemFieldSetArgs,
    cli {
        ask_by_default: true,
    },
);

cloud_terrastodon_app::register_cli_prepare!(
    AzureDevOpsWorkItemFieldSetArgs,
    prepare_work_item_field_set
);
