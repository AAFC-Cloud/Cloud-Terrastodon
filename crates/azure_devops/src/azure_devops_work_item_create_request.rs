use arbitrary::Arbitrary;
use cloud_terrastodon_auth_types::AzureDevOpsAuthSelection;
use cloud_terrastodon_azure_devops_types::AzureDevOpsJsonPatch;
use cloud_terrastodon_azure_devops_types::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops_types::AzureDevOpsProjectArgument;
use cloud_terrastodon_azure_devops_types::AzureDevOpsWorkItemType;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::OperationAuthentication;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::SingleActionSubspace;
use cloud_terrastodon_rest::RequestHeaders;
use cloud_terrastodon_rest::RestRequest;
use facet::Facet;
use facet::Shape;
use reqwest::Method;
use reqwest::Url;
use std::borrow::Cow;

#[derive(Debug, Clone, Facet)]
#[facet(traits(Clone))]
pub struct AzureDevOpsWorkItemCreateRequest<'a> {
    pub org_url: Cow<'a, AzureDevOpsOrganizationUrl>,
    pub project: AzureDevOpsProjectArgument<'a>,
    pub auth_selection: AzureDevOpsAuthSelection,
    pub work_item_type: AzureDevOpsWorkItemType,
    pub patch: AzureDevOpsJsonPatch,
    /// Indicate whether to validate the changes without saving the work item.
    pub validate_only: bool,
    /// Do not fire any notifications for this change.
    pub suppress_notifications: bool,
}

impl<'a> Arbitrary<'a> for AzureDevOpsWorkItemCreateRequest<'static> {
    fn arbitrary(u: &mut arbitrary::Unstructured<'a>) -> arbitrary::Result<Self> {
        Ok(Self {
            org_url: Cow::Owned(AzureDevOpsOrganizationUrl::arbitrary(u)?),
            project: AzureDevOpsProjectArgument::arbitrary(u)?.into_owned(),
            auth_selection: AzureDevOpsAuthSelection::arbitrary(u)?,
            work_item_type: AzureDevOpsWorkItemType::arbitrary(u)?,
            patch: AzureDevOpsJsonPatch::arbitrary(u)?,
            validate_only: bool::arbitrary(u)?,
            suppress_notifications: bool::arbitrary(u)?,
        })
    }
}

impl Operation for AzureDevOpsWorkItemCreateRequest<'_> {
    type Subspace = SingleActionSubspace;
    type Error = eyre::Report;
    type Output = cloud_terrastodon_azure_types::ArbitraryJson;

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
        ActionSubspaceSpec::leaf(&[Effect::Write])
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
            let mut url = Url::parse(&self.org_url.to_string())?;
            {
                let mut path = url
                    .path_segments_mut()
                    .map_err(|_| eyre::eyre!("Invalid organization URL"))?;
                path.pop_if_empty();
                path.push(&self.project.to_string());
                path.extend(["_apis", "wit", "workitems"])
                    .push(&format!("${}", self.work_item_type));
            }
            url.query_pairs_mut().append_pair("api-version", "7.1");
            url.query_pairs_mut()
                .append_pair(
                    "validateOnly",
                    if self.validate_only { "true" } else { "false" },
                )
                .append_pair(
                    "suppressNotifications",
                    if self.suppress_notifications {
                        "true"
                    } else {
                        "false"
                    },
                )
                .append_pair("$expand", "all");
            let request = RestRequest::from_method_and_url(Method::POST, url)?
                .headers(RequestHeaders::from_header(
                    "Content-Type",
                    "application/json-patch+json",
                )?)
                .body(facet_json::to_string(&self.patch)?);
            request
                .authentication(self.auth_selection.into())
                .receive(&executor)
                .await
        })
    }
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsWorkItemCreateRequest<'static>);
cloud_terrastodon_registry::register_arbitrary!(AzureDevOpsWorkItemCreateRequest<'static>);
cloud_terrastodon_registry::register_operation!(AzureDevOpsWorkItemCreateRequest<'static>);
