use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_cli::AzureDevOpsAuthenticationArgs;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops::AzureDevOpsProjectArgument;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemEdits;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemId;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemUpdateRequest;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use facet::Facet;
use std::borrow::Cow;

#[derive(Debug, Clone, Facet)]
pub struct AzureDevOpsWorkItemUpdateArgs {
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

impl AzureDevOpsWorkItemUpdateArgs {
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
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
        let auth_selection = self.authentication.resolve(&self.org, executor).await?;
        let item = AzureDevOpsWorkItemUpdateRequest {
            org_url: Cow::Owned(self.org),
            project: Some(self.project),
            auth_selection,
            id: self.id,
            patch,
            validate_only: self.validate_only,
            suppress_notifications: self.suppress_notifications,
            if_rev: self.if_rev,
        }
        .execute(executor)
        .await?;
        Ok(CliOutput::facet(item))
    }
}
