use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureDevOpsAuthenticationArgs;
use cloud_terrastodon_azure::ArbitraryJson;
use cloud_terrastodon_azure_devops::AzureDevOpsJsonPatch;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops::AzureDevOpsProjectArgument;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemCreateRequest;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemId;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemPatchFields;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemRelationInput;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemType;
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
pub struct AzureDevOpsWorkItemCreateArgs {
    #[facet(figue::named, figue::alias = "org")]
    pub organization: AzureDevOpsOrganizationUrl,
    #[facet(figue::named)]
    pub project: AzureDevOpsProjectArgument<'static>,
    #[facet(flatten)]
    pub authentication: AzureDevOpsAuthenticationArgs,
    /// Work item type name, including custom project types.
    #[facet(figue::named, rename = "type")]
    pub work_item_type: AzureDevOpsWorkItemType,
    /// Title, or supply System.Title in --fields.
    #[facet(figue::named)]
    pub title: Option<String>,
    /// JSON field object, or @file. Values retain their JSON types.
    #[facet(figue::named)]
    pub fields: Option<String>,
    /// JSON array of {rel,url,attributes} inputs, or @file.
    #[facet(figue::named)]
    pub relations: Option<String>,
    /// Link to this existing parent in the create request.
    #[facet(figue::named)]
    pub parent: Option<AzureDevOpsWorkItemId>,
    /// Ask the server to validate without saving changes.
    #[facet(figue::named, default)]
    pub validate_only: bool,
    /// Suppress notifications for this change.
    #[facet(figue::named, default)]
    pub suppress_notifications: bool,
}

impl Operation for AzureDevOpsWorkItemCreateArgs {
    type Subspace = SingleActionSubspace;
    type Output = ArbitraryJson;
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
            [action_subspace_ref::<
                AzureDevOpsWorkItemCreateRequest<'static>,
            >(SingleActionSubspace::Default)],
        )
    }

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            let mut fields: AzureDevOpsWorkItemPatchFields = match self.fields {
                Some(input) => {
                    let body = cloud_terrastodon_rest::read_optional_body(Some(input))
                        .await?
                        .ok_or_else(|| eyre::eyre!("Missing JSON input"))?;
                    facet_json::from_str(&body).wrap_err("Invalid JSON input")?
                }
                None => Default::default(),
            };
            if let Some(title) = self.title {
                ensure!(
                    !fields.contains_key("System.Title"),
                    "Supply the title once, through --title or --fields"
                );
                fields.insert(
                    "System.Title".parse()?,
                    ArbitraryJson::try_from_facet(&title)?,
                );
            }
            let mut relations: Vec<AzureDevOpsWorkItemRelationInput> = match self.relations {
                Some(input) => {
                    let body = cloud_terrastodon_rest::read_optional_body(Some(input))
                        .await?
                        .ok_or_else(|| eyre::eyre!("Missing JSON input"))?;
                    facet_json::from_str(&body).wrap_err("Invalid JSON input")?
                }
                None => Vec::new(),
            };
            let auth_selection = self
                .authentication
                .resolve(&self.organization, &executor)
                .await?;
            if let Some(parent) = self.parent {
                relations.push(AzureDevOpsWorkItemRelationInput::parent(
                    &self.organization,
                    parent,
                )?);
            }
            let patch = AzureDevOpsJsonPatch::work_item_create_patch(fields, &relations)?;
            AzureDevOpsWorkItemCreateRequest {
                org_url: Cow::Owned(self.organization),
                project: self.project,
                auth_selection,
                work_item_type: self.work_item_type,
                patch,
                validate_only: self.validate_only,
                suppress_notifications: self.suppress_notifications,
            }
            .execute(&executor)
            .await
        })
    }
}

impl AzureDevOpsWorkItemCreateArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        Ok(CliOutput::facet(self.execute(executor).await?))
    }
}

async fn prepare_work_item_create(
    args: &mut AzureDevOpsWorkItemCreateArgs,
    executor: &CloudTerrastodonExecutor,
) -> Result<Option<ResolvedAuthenticationScope>> {
    args.authentication
        .pin_authentication_scope(&args.organization, executor)
        .await
        .wrap_err("resolving the standalone shell's Azure DevOps identity")
        .map(Some)
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsWorkItemCreateArgs);

cloud_terrastodon_registry::register_operation!(AzureDevOpsWorkItemCreateArgs, cli);

cloud_terrastodon_app::register_cli_prepare!(
    AzureDevOpsWorkItemCreateArgs,
    prepare_work_item_create
);
