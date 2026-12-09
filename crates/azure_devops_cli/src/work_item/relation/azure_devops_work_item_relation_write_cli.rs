use crate::work_item::relation::show::AzureDevOpsWorkItemRelationShowArgs;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemRelationChange;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemRelationChangeRequest;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemRelationInput;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemRelationInputAttributes;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemRelationSelector;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use facet::Facet;
use std::borrow::Cow;

#[derive(Debug, Clone, Facet)]
pub struct AzureDevOpsWorkItemRelationWriteArgs {
    #[facet(flatten)]
    pub relation: AzureDevOpsWorkItemRelationShowArgs,
    /// JSON object containing comment and/or isLocked, or @file.
    #[facet(figue::named)]
    pub attributes: Option<String>,
    /// Comment to associate with this link.
    #[facet(figue::named)]
    pub comment: Option<String>,
    /// Ask the server to validate without saving changes.
    #[facet(figue::named, default)]
    pub validate_only: bool,
    /// Do not fire any notifications for this change.
    #[facet(figue::named, default)]
    pub suppress_notifications: bool,
    /// Require this revision before changing the work item.
    #[facet(figue::named)]
    pub if_rev: Option<i32>,
}

impl AzureDevOpsWorkItemRelationWriteArgs {
    pub(crate) async fn invoke(
        self,
        create: bool,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<CliOutput> {
        let mut attributes: AzureDevOpsWorkItemRelationInputAttributes = match self.attributes {
            Some(input) => {
                let body = cloud_terrastodon_rest::read_optional_body(Some(input))
                    .await?
                    .ok_or_else(|| eyre::eyre!("Missing JSON input"))?;
                facet_json::from_str(&body).wrap_err("Invalid JSON input")?
            }
            None => Default::default(),
        };
        if let Some(comment) = self.comment {
            ensure!(
                attributes.comment.is_none(),
                "Supply a relation comment only once"
            );
            attributes.comment = Some(comment);
        }
        let target = self
            .relation
            .target
            .into_relation_url(&self.relation.organization);
        let auth_selection = self
            .relation
            .authentication
            .resolve(&self.relation.organization, executor)
            .await?;
        let change = if create {
            AzureDevOpsWorkItemRelationChange::Create(AzureDevOpsWorkItemRelationInput {
                rel: self.relation.relation_type,
                url: target,
                attributes,
            })
        } else {
            AzureDevOpsWorkItemRelationChange::Update {
                selector: AzureDevOpsWorkItemRelationSelector {
                    rel: self.relation.relation_type,
                    target: target.into_work_item()?,
                },
                attributes,
            }
        };
        let item = AzureDevOpsWorkItemRelationChangeRequest {
            org_url: Cow::Owned(self.relation.organization),
            project: Some(self.relation.project),
            auth_selection,
            id: self.relation.id,
            change,
            validate_only: self.validate_only,
            suppress_notifications: self.suppress_notifications,
            if_rev: self.if_rev,
        }
        .execute(executor)
        .await?;
        Ok(CliOutput::facet(item))
    }
}
