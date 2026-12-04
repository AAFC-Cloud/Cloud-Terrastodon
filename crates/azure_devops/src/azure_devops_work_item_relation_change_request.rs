use crate::AzureDevOpsWorkItemGetRequest;
use crate::AzureDevOpsWorkItemUpdateRequest;
use crate::azure_devops_work_item_relation_change::AzureDevOpsWorkItemRelationChange;
use arbitrary::Arbitrary;
use cloud_terrastodon_auth_types::AzureDevOpsAuthSelection;
use cloud_terrastodon_azure_devops_types::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops_types::AzureDevOpsProjectArgument;
use cloud_terrastodon_azure_devops_types::AzureDevOpsWorkItemExpand;
use cloud_terrastodon_azure_devops_types::AzureDevOpsWorkItemId;
use cloud_terrastodon_azure_types::ArbitraryJson;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_execution::ExecutionFuture;
use eyre::ensure;
use facet::Facet;
use std::borrow::Cow;

/// Read current relations and apply a revision-guarded [work item update](https://learn.microsoft.com/en-us/rest/api/azure/devops/wit/work-items/update?view=azure-devops-rest-7.1).
#[derive(Debug, Clone, Facet)]
#[facet(traits(Clone))]
pub struct AzureDevOpsWorkItemRelationChangeRequest<'a> {
    pub org_url: Cow<'a, AzureDevOpsOrganizationUrl>,
    pub project: Option<AzureDevOpsProjectArgument<'a>>,
    pub auth_selection: AzureDevOpsAuthSelection,
    pub id: AzureDevOpsWorkItemId,
    pub change: AzureDevOpsWorkItemRelationChange,
    /// Indicate whether to validate the changes without saving the work item.
    pub validate_only: bool,
    /// Do not fire notifications for this change.
    pub suppress_notifications: bool,
    pub if_rev: Option<i32>,
}

impl<'a> Arbitrary<'a> for AzureDevOpsWorkItemRelationChangeRequest<'static> {
    fn arbitrary(u: &mut arbitrary::Unstructured<'a>) -> arbitrary::Result<Self> {
        Ok(Self {
            org_url: Cow::Owned(AzureDevOpsOrganizationUrl::arbitrary(u)?),
            project: Option::<AzureDevOpsProjectArgument<'static>>::arbitrary(u)?,
            auth_selection: AzureDevOpsAuthSelection::arbitrary(u)?,
            id: AzureDevOpsWorkItemId::arbitrary(u)?,
            change: AzureDevOpsWorkItemRelationChange::arbitrary(u)?,
            validate_only: bool::arbitrary(u)?,
            suppress_notifications: bool::arbitrary(u)?,
            if_rev: Option::<i32>::arbitrary(u)?,
        })
    }
}

impl<'a> ExecutableRequest for AzureDevOpsWorkItemRelationChangeRequest<'a> {
    fn bind_authentication(
        &self,
        executor: CloudTerrastodonExecutor,
    ) -> Result<CloudTerrastodonExecutor, Self::Error> {
        executor.validate_authentication_target(
            &self.auth_selection.into(),
            &self.org_url.api_url("dev.azure.com", "_apis", &[])?,
        )?;
        executor.with_authentication_lease(&self.auth_selection.into())
    }

    type Error = eyre::Report;
    type Output = ArbitraryJson;

    fn run<'exec>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'exec, Self::Output>
    where
        Self: 'exec,
        Self::Output: 'exec,
    {
        Box::pin(async move {
            // The relation indexes used in the patch must describe the current revision.
            let item = AzureDevOpsWorkItemGetRequest {
                org_url: Cow::Borrowed(self.org_url.as_ref()),
                project: self.project.clone(),
                auth_selection: self.auth_selection,
                id: self.id,
                expand: AzureDevOpsWorkItemExpand::All,
                fields: Vec::new(),
                as_of: None,
            }
            .execute(&executor)
            .with_invalidation(true)
            .await?;
            if let Some(revision) = self.if_rev {
                ensure!(revision == item.rev, "Work item revision has changed");
            }

            let patch = self.change.patch(self.org_url.as_ref(), &item)?;
            let updated = AzureDevOpsWorkItemUpdateRequest {
                org_url: self.org_url,
                project: self.project,
                auth_selection: self.auth_selection,
                id: self.id,
                patch,
                validate_only: self.validate_only,
                suppress_notifications: self.suppress_notifications,
                if_rev: Some(item.rev),
            }
            .execute(&executor)
            .await?;
            ArbitraryJson::try_from_facet(&updated)
        })
    }
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsWorkItemRelationChangeRequest<'static>);
cloud_terrastodon_registry::register_arbitrary!(AzureDevOpsWorkItemRelationChangeRequest<'static>);
cloud_terrastodon_registry_execution::register_executable_request!(
    AzureDevOpsWorkItemRelationChangeRequest<'static> => ArbitraryJson,
    effects = [Read, Write]
);
