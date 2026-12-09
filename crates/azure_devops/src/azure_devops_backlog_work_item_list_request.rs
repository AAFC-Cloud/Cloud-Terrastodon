use crate::AzureDevOpsWorkItemsGetRequest;
use arbitrary::Arbitrary;
use cloud_terrastodon_auth_types::AzureDevOpsAuthSelection;
use cloud_terrastodon_azure_devops_types::AzureDevOpsBacklogId;
use cloud_terrastodon_azure_devops_types::AzureDevOpsBacklogWorkItemLinks;
use cloud_terrastodon_azure_devops_types::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops_types::AzureDevOpsProjectArgument;
use cloud_terrastodon_azure_devops_types::AzureDevOpsTeamId;
use cloud_terrastodon_azure_devops_types::AzureDevOpsWorkItem;
use cloud_terrastodon_azure_devops_types::AzureDevOpsWorkItemExpand;
use cloud_terrastodon_azure_devops_types::AzureDevOpsWorkItemId;
use cloud_terrastodon_cache::CacheKey;
use cloud_terrastodon_cache::CacheOperationOwner;
use cloud_terrastodon_cache::HasCacheKey;
use cloud_terrastodon_cache::InvalidatesOwnCacheKey;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::OperationAuthentication;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_pathing::sanitize_windows_path_component;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::SingleActionSubspace;
use cloud_terrastodon_rest::RestRequest;
use cloud_terrastodon_rest::RestService;
use eyre::Result;
use facet::Facet;
use facet::Shape;
use reqwest::Method;
use std::borrow::Cow;
use std::path::PathBuf;
use std::sync::Arc;

/// Read the [work items in a backlog level](https://learn.microsoft.com/en-us/rest/api/azure/devops/work/backlogs/get-backlog-level-work-items?view=azure-devops-rest-7.1).
#[derive(Debug, Clone, Facet)]
#[facet(traits(Clone))]
pub struct AzureDevOpsBacklogWorkItemListRequest<'a> {
    pub org_url: Cow<'a, AzureDevOpsOrganizationUrl>,
    pub project: AzureDevOpsProjectArgument<'a>,
    pub auth_selection: AzureDevOpsAuthSelection,
    pub team: AzureDevOpsTeamId,
    pub backlog: AzureDevOpsBacklogId,
}

impl<'a> Arbitrary<'a> for AzureDevOpsBacklogWorkItemListRequest<'static> {
    fn arbitrary(u: &mut arbitrary::Unstructured<'a>) -> arbitrary::Result<Self> {
        Ok(Self {
            org_url: Cow::Owned(u.arbitrary()?),
            project: AzureDevOpsProjectArgument::arbitrary(u)?.into_owned(),
            auth_selection: u.arbitrary()?,
            team: u.arbitrary()?,
            backlog: u.arbitrary()?,
        })
    }
}

impl HasCacheKey for AzureDevOpsBacklogWorkItemListRequest<'_> {
    fn cache_key(&self) -> Result<CacheKey> {
        let mut path = PathBuf::from("az/devops");
        if self.org_url.collection_name().is_some() {
            path.push("server");
            path.push(self.org_url.instance_scheme());
            for segment in self.org_url.instance_authority_and_path().split('/') {
                path.push(sanitize_windows_path_component(segment));
            }
            path.push("collection");
        }
        path.push(sanitize_windows_path_component(self.org_url.name()));
        path.push("project");
        match &self.project {
            AzureDevOpsProjectArgument::Id(id) => {
                path.push("id");
                path.push(id.to_string());
            }
            AzureDevOpsProjectArgument::Name(name) => {
                path.push("name");
                path.push(sanitize_windows_path_component(&name.to_ascii_lowercase()));
            }
        }
        path.push("team");
        path.push(self.team.to_string());
        path.push("backlog");
        path.push(sanitize_windows_path_component(self.backlog.as_str()));
        path.push("work-items");
        CacheKey::from_relative_path(path)
    }
}

impl InvalidatesOwnCacheKey for AzureDevOpsBacklogWorkItemListRequest<'_> {}

impl Operation for AzureDevOpsBacklogWorkItemListRequest<'_> {
    type Subspace = SingleActionSubspace;
    type Error = eyre::Report;
    type Output = Vec<Arc<AzureDevOpsWorkItem>>;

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
            let key = self.cache_key()?;
            let mut url = self
                .org_url
                .api_url("dev.azure.com", "", &[("api-version", "7.1")])?;
            url.path_segments_mut()
                .map_err(|()| eyre::eyre!("organization URL must have a hierarchical path"))?
                .pop_if_empty()
                .extend([
                    &self.project.to_string(),
                    &self.team.to_string(),
                    "_apis",
                    "work",
                    "backlogs",
                    self.backlog.as_str(),
                    "workItems",
                ]);
            // The backlog API returns identities and links. Fetch fields in batches
            // and preserve service order while omitting items that have become unavailable.
            let links = RestRequest::from_method_and_url_for_service(
                Method::GET,
                url,
                RestService::AzureDevOps,
            )?
            .cache(key.join("membership")?)
            .authentication(self.auth_selection.into())
            .receive_cached::<AzureDevOpsBacklogWorkItemLinks>(
                &executor,
                CacheOperationOwner::of::<AzureDevOpsBacklogWorkItemListRequest<'static>>(),
            )
            .await?;
            let ids: Vec<AzureDevOpsWorkItemId> =
                links.work_items.iter().map(|link| link.target.id).collect();
            executor.cancellation().bail_if_cancelled()?;
            if ids.is_empty() {
                return Ok(Vec::new());
            }
            AzureDevOpsWorkItemsGetRequest {
                org_url: self.org_url,
                project: Some(self.project),
                auth_selection: self.auth_selection,
                ids,
                expand: AzureDevOpsWorkItemExpand::None,
                fields: AzureDevOpsWorkItemsGetRequest::inventory_fields(),
                as_of: None,
            }
            .load_available_cached(&executor, key.join("batches")?)
            .await
        })
    }
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsBacklogWorkItemListRequest<'static>);
cloud_terrastodon_registry::register_arbitrary!(AzureDevOpsBacklogWorkItemListRequest<'static>);
cloud_terrastodon_registry::register_operation!(AzureDevOpsBacklogWorkItemListRequest<'static>);
