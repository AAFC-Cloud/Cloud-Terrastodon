use arbitrary::Arbitrary;
use cloud_terrastodon_auth_types::AzureDevOpsAuthSelection;
use cloud_terrastodon_azure_devops_types::AzureDevOpsCollectionResponse;
use cloud_terrastodon_azure_devops_types::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops_types::AzureDevOpsProjectId;
use cloud_terrastodon_azure_devops_types::AzureDevOpsRepo;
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
use facet::Facet;
use facet::Shape;
use reqwest::Method;
use std::borrow::Cow;
use std::path::PathBuf;
use std::sync::Arc;

/// Repositories belonging to one explicitly selected project.
/// <https://learn.microsoft.com/en-us/rest/api/azure/devops/git/repositories/list?view=azure-devops-rest-7.1>
#[derive(Clone, Debug, Facet)]
#[facet(traits(Clone))]
pub struct AzureDevOpsRepositoriesListRequest<'a> {
    pub org_url: Cow<'a, AzureDevOpsOrganizationUrl>,
    pub project_id: AzureDevOpsProjectId,
    pub auth_selection: AzureDevOpsAuthSelection,
}

impl<'a> Arbitrary<'a> for AzureDevOpsRepositoriesListRequest<'static> {
    fn arbitrary(u: &mut arbitrary::Unstructured<'a>) -> arbitrary::Result<Self> {
        Ok(Self {
            org_url: Cow::Owned(u.arbitrary()?),
            project_id: u.arbitrary()?,
            auth_selection: AzureDevOpsAuthSelection::arbitrary(u)?,
        })
    }
}

impl HasCacheKey for AzureDevOpsRepositoriesListRequest<'_> {
    fn cache_key(&self) -> eyre::Result<CacheKey> {
        let mut cache_path = PathBuf::from_iter(["az", "devops"]);
        if self.org_url.collection_name().is_some() {
            cache_path.push("server");
            cache_path.push(self.org_url.instance_scheme());
            for segment in self.org_url.instance_authority_and_path().split('/') {
                cache_path.push(sanitize_windows_path_component(segment));
            }
            cache_path.push("collection");
        }
        cache_path.push(sanitize_windows_path_component(self.org_url.name()));
        cache_path.extend(["repos", "list", &self.project_id.to_string()]);

        CacheKey::from_relative_path(cache_path)
    }
}
impl InvalidatesOwnCacheKey for AzureDevOpsRepositoriesListRequest<'_> {}

impl Operation for AzureDevOpsRepositoriesListRequest<'_> {
    type Subspace = SingleActionSubspace;
    type Error = eyre::Report;
    type Output = Arc<Vec<AzureDevOpsRepo>>;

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

    fn invoke<'a>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'a, Self::Output>
    where
        Self: 'a,
    {
        Box::pin(async move {
            // https://learn.microsoft.com/en-us/rest/api/azure/devops/git/repositories/list?view=azure-devops-rest-7.1
            let mut url = self
                .org_url
                .api_url("dev.azure.com", "", &[("api-version", "7.1")])?;
            url.path_segments_mut()
                .map_err(|()| eyre::eyre!("organization URL must have a hierarchical path"))?
                .pop_if_empty()
                .extend([&self.project_id.to_string(), "_apis", "git", "repositories"]);

            let response = RestRequest::from_method_and_url_for_service(
                Method::GET,
                url,
                RestService::AzureDevOps,
            )?
            .cache(self.cache_key()?)
            .authentication(self.auth_selection.into())
            .receive_cached::<AzureDevOpsCollectionResponse<Arc<Vec<AzureDevOpsRepo>>>>(
                &executor,
                CacheOperationOwner::of::<AzureDevOpsRepositoriesListRequest<'static>>(),
            )
            .await?;
            Ok(Arc::clone(&response.value))
        })
    }
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsRepositoriesListRequest<'static>);
cloud_terrastodon_registry::register_arbitrary!(AzureDevOpsRepositoriesListRequest<'static>);
cloud_terrastodon_registry::register_operation!(AzureDevOpsRepositoriesListRequest<'static>);

cloud_terrastodon_registry_execution::register_runtime_test!(
    AzureDevOpsRepositoriesListRequest<'static>,
    name = "azure-devops-repositories-list",
    cached
);
