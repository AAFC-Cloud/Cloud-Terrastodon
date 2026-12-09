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
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::OperationAuthentication;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_execution::action_subspace_ref;
use cloud_terrastodon_execution::legacy_request_subspace_ref;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::SingleActionSubspace;
use eyre::ensure;
use facet::Facet;
use facet::Shape;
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

impl Operation for AzureDevOpsWorkItemRelationChangeRequest<'_> {
    type Subspace = SingleActionSubspace;
    type Error = eyre::Report;
    type Output = ArbitraryJson;

    const OPERATION_SHAPE: &'static Shape = <Self as Facet<'_>>::SHAPE;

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
                legacy_request_subspace_ref::<AzureDevOpsWorkItemGetRequest<'static>>(),
                action_subspace_ref::<AzureDevOpsWorkItemUpdateRequest<'static>>(
                    SingleActionSubspace::Default,
                ),
            ],
        )
    }

    fn authentication(&self) -> Result<Option<OperationAuthentication>, Self::Error> {
        Ok(Some(OperationAuthentication {
            selection: self.auth_selection.into(),
            target: self.org_url.api_url("dev.azure.com", "_apis", &[])?,
        }))
    }

    fn invoke<'exec>(
        self,
        executor: CloudTerrastodonExecutor,
    ) -> ExecutionFuture<'exec, Self::Output>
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
cloud_terrastodon_registry::register_operation!(AzureDevOpsWorkItemRelationChangeRequest<'static>);
