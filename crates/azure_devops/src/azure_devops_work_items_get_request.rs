use crate::WorkItemListResponse;
use arbitrary::Arbitrary;
use cloud_terrastodon_auth_types::AzureDevOpsAuthSelection;
use cloud_terrastodon_azure_devops_types::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops_types::AzureDevOpsProjectArgument;
use cloud_terrastodon_azure_devops_types::AzureDevOpsWorkItem;
use cloud_terrastodon_azure_devops_types::AzureDevOpsWorkItemExpand;
use cloud_terrastodon_azure_devops_types::AzureDevOpsWorkItemId;
use cloud_terrastodon_cache::CacheKey;
use cloud_terrastodon_cache::CacheOperationOwner;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::OperationAuthentication;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::SingleActionSubspace;
use cloud_terrastodon_rest::RestRequest;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use facet::Shape;
use jiff::Timestamp;
use reqwest::Method;
use reqwest::Url;
use std::borrow::Borrow;
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::future::Future;
use std::sync::Arc;

#[derive(Debug, Clone, Facet)]
#[facet(traits(Clone))]
pub struct AzureDevOpsWorkItemsGetRequest<'a> {
    pub org_url: Cow<'a, AzureDevOpsOrganizationUrl>,
    pub project: Option<AzureDevOpsProjectArgument<'a>>,
    pub auth_selection: AzureDevOpsAuthSelection,
    pub ids: Vec<AzureDevOpsWorkItemId>,
    pub expand: AzureDevOpsWorkItemExpand,
    pub fields: Vec<String>,
    /// Read the work item state as of this UTC date-time snapshot.
    ///
    /// Azure DevOps expects an ISO 8601 date-time string, for example
    /// `2017-12-21T19:42:54.230Z`. See the official [`List Work Items`](https://learn.microsoft.com/en-us/rest/api/azure/devops/wit/work-items/list?view=azure-devops-rest-7.1)
    /// documentation for the `asOf` query parameter.
    pub as_of: Option<Timestamp>,
}

impl<'a> Arbitrary<'a> for AzureDevOpsWorkItemsGetRequest<'static> {
    fn arbitrary(u: &mut arbitrary::Unstructured<'a>) -> arbitrary::Result<Self> {
        Ok(Self {
            org_url: Cow::Owned(AzureDevOpsOrganizationUrl::arbitrary(u)?),
            project: Some(AzureDevOpsProjectArgument::arbitrary(u)?.into_owned()),
            auth_selection: AzureDevOpsAuthSelection::arbitrary(u)?,
            ids: Vec::<AzureDevOpsWorkItemId>::arbitrary(u)?,
            expand: AzureDevOpsWorkItemExpand::arbitrary(u)?,
            fields: Vec::<String>::arbitrary(u)?,
            as_of: Option::<Timestamp>::arbitrary(u)?,
        })
    }
}

impl AzureDevOpsWorkItemsGetRequest<'_> {
    /// List fields shared by recent work items, backlog members, and ancestor context.
    pub(crate) fn inventory_fields() -> Vec<String> {
        [
            "System.Title",
            "System.WorkItemType",
            "System.State",
            "System.ChangedDate",
            "System.Parent",
        ]
        .map(str::to_owned)
        .into()
    }

    /// Read reusable batches within the scope of a project work item listing.
    pub(crate) async fn load_cached(
        self,
        executor: &CloudTerrastodonExecutor,
        key: CacheKey,
    ) -> Result<Vec<Arc<AzureDevOpsWorkItem>>> {
        self.load_batches_cached(executor, key, false).await
    }

    /// Inventory reads may omit inaccessible or deleted IDs returned by a listing.
    pub(crate) async fn load_available_cached(
        self,
        executor: &CloudTerrastodonExecutor,
        key: CacheKey,
    ) -> Result<Vec<Arc<AzureDevOpsWorkItem>>> {
        self.load_batches_cached(executor, key, true).await
    }

    async fn load_batches_cached(
        self,
        executor: &CloudTerrastodonExecutor,
        key: CacheKey,
        omit_unavailable: bool,
    ) -> Result<Vec<Arc<AzureDevOpsWorkItem>>> {
        self.load_batches(executor, omit_unavailable, |request, index| {
            let batch_key = key.join(index.to_string());
            async move {
                let response = request
                    .cache(batch_key?)
                    .receive_cached::<WorkItemListResponse<Arc<AzureDevOpsWorkItem>>>(
                        executor,
                        CacheOperationOwner::of::<AzureDevOpsWorkItemsGetRequest<'static>>(),
                    )
                    .await?;
                Ok(response.value.clone())
            }
        })
        .await
    }

    async fn load_batches<T, F>(
        self,
        executor: &CloudTerrastodonExecutor,
        omit_unavailable: bool,
        mut receive: impl FnMut(RestRequest, usize) -> F,
    ) -> Result<Vec<T>>
    where
        T: Borrow<AzureDevOpsWorkItem>,
        F: Future<Output = Result<Vec<T>>>,
    {
        ensure!(!self.ids.is_empty(), "Specify at least one work item ID");
        let mut seen = BTreeSet::new();
        let ids: Vec<_> = self
            .ids
            .iter()
            .copied()
            .filter(|id| seen.insert(*id))
            .collect();
        let mut items = BTreeMap::new();
        for (index, chunk) in ids.chunks(200).enumerate() {
            executor.cancellation().bail_if_cancelled()?;
            #[derive(Facet)]
            #[facet(rename_all = "camelCase")]
            struct Body {
                ids: Vec<AzureDevOpsWorkItemId>,
                #[facet(rename = "$expand")]
                expand: AzureDevOpsWorkItemExpand,
                #[facet(skip_serializing_if = Vec::is_empty)]
                fields: Vec<String>,
                #[facet(skip_serializing_if = Option::is_none)]
                as_of: Option<Timestamp>,
                error_policy: String,
            }

            let body = Body {
                ids: chunk.to_vec(),
                expand: self.expand,
                fields: self.fields.clone(),
                as_of: self.as_of,
                error_policy: if omit_unavailable { "omit" } else { "fail" }.to_owned(),
            };
            let mut url = Url::parse(&self.org_url.to_string())?;
            {
                let mut path = url
                    .path_segments_mut()
                    .map_err(|_| eyre::eyre!("Invalid organization URL"))?;
                path.pop_if_empty();
                if let Some(project) = &self.project {
                    path.push(&project.to_string());
                }
                path.extend(["_apis", "wit", "workitemsbatch"]);
            }
            url.query_pairs_mut().append_pair("api-version", "7.1");
            let request = RestRequest::from_method_and_url(Method::POST, url)?
                .cancellation_safe()
                .body(facet_json::to_string(&body)?)
                .authentication(self.auth_selection.into());
            for item in receive(request, index).await? {
                let id = item.borrow().id;
                ensure!(
                    seen.contains(&id),
                    "Batch response contained an unrequested work item"
                );
                ensure!(
                    items.insert(id, item).is_none(),
                    "Batch response contained a duplicate work item"
                );
            }
        }
        if omit_unavailable {
            return Ok(ids.into_iter().filter_map(|id| items.remove(&id)).collect());
        }
        ids.into_iter()
            .map(|id| {
                items.remove(&id).ok_or_else(|| {
                    eyre::eyre!("A requested work item was missing from the response")
                })
            })
            .collect()
    }
}

impl Operation for AzureDevOpsWorkItemsGetRequest<'_> {
    type Subspace = SingleActionSubspace;
    type Error = eyre::Report;
    type Output = Vec<AzureDevOpsWorkItem>;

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
        ActionSubspaceSpec::leaf(&[Effect::Read])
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
            self.load_batches(&executor, false, |request, _| {
                let response =
                    request.receive::<WorkItemListResponse<AzureDevOpsWorkItem>>(&executor);
                async move { Ok(response.await?.value) }
            })
            .await
        })
    }
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsWorkItemsGetRequest<'static>);
cloud_terrastodon_registry::register_arbitrary!(AzureDevOpsWorkItemsGetRequest<'static>);
cloud_terrastodon_registry::register_operation!(AzureDevOpsWorkItemsGetRequest<'static>);
