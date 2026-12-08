use arbitrary::Arbitrary;
use cloud_terrastodon_auth_types::AzureDevOpsAuthSelection;
use cloud_terrastodon_azure_devops_types::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops_types::AzureDevOpsProjectArgument;
use cloud_terrastodon_azure_devops_types::AzureDevOpsWorkItem;
use cloud_terrastodon_azure_devops_types::AzureDevOpsWorkItemExpand;
use cloud_terrastodon_azure_devops_types::AzureDevOpsWorkItemId;
use cloud_terrastodon_azure_devops_types::AzureDevOpsWorkItemUrl;
use cloud_terrastodon_cache::CacheKey;
use cloud_terrastodon_cache::CacheOperationOwner;
use cloud_terrastodon_cache::HasCacheKey;
use cloud_terrastodon_cache::InvalidatesOwnCacheKey;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::InvocationPlan;
use cloud_terrastodon_pathing::sanitize_windows_path_component;
use cloud_terrastodon_rest::RestRequest;
use eyre::ensure;
use facet::Facet;
use jiff::Timestamp;
use reqwest::Method;
use std::borrow::Cow;
use std::path::PathBuf;
use std::sync::Arc;

/// [Get a work item](https://learn.microsoft.com/en-us/rest/api/azure/devops/wit/work-items/get-work-item?view=azure-devops-rest-7.1) by ID, with optional field selection, expansion, and historical snapshot.
#[must_use = "This request does nothing until executed"]
#[derive(Debug, Clone, Facet)]
#[facet(traits(Clone))]
pub struct AzureDevOpsWorkItemGetRequest<'a> {
    pub org_url: Cow<'a, AzureDevOpsOrganizationUrl>,
    pub project: Option<AzureDevOpsProjectArgument<'a>>,
    pub auth_selection: AzureDevOpsAuthSelection,
    pub id: AzureDevOpsWorkItemId,
    pub expand: AzureDevOpsWorkItemExpand,
    pub fields: Vec<String>,
    /// Read the work item state as of this UTC date-time snapshot.
    ///
    /// Azure DevOps expects an ISO 8601 date-time string, for example
    /// `2017-12-21T19:42:54.230Z`. See the official [`Get Work Item`](https://learn.microsoft.com/en-us/rest/api/azure/devops/wit/work-items/get-work-item?view=azure-devops-rest-7.1)
    /// documentation for the `asOf` query parameter.
    pub as_of: Option<Timestamp>,
}

impl<'a> Arbitrary<'a> for AzureDevOpsWorkItemGetRequest<'static> {
    fn arbitrary(u: &mut arbitrary::Unstructured<'a>) -> arbitrary::Result<Self> {
        Ok(Self {
            org_url: Cow::Owned(AzureDevOpsOrganizationUrl::arbitrary(u)?),
            project: Some(AzureDevOpsProjectArgument::arbitrary(u)?.into_owned()),
            auth_selection: AzureDevOpsAuthSelection::arbitrary(u)?,
            id: AzureDevOpsWorkItemId::arbitrary(u)?,
            expand: AzureDevOpsWorkItemExpand::arbitrary(u)?,
            fields: Vec::<String>::arbitrary(u)?,
            as_of: Option::<Timestamp>::arbitrary(u)?,
        })
    }
}

impl HasCacheKey for AzureDevOpsWorkItemGetRequest<'_> {
    fn cache_key(&self) -> eyre::Result<CacheKey> {
        let mut path = PathBuf::from("az/devops");
        if self.org_url.collection_name().is_some() {
            path.push("server");
            path.push(self.org_url.instance_scheme());
            path.extend(
                self.org_url
                    .instance_authority_and_path()
                    .split('/')
                    .map(sanitize_windows_path_component),
            );
            path.push("org");
            path.push(sanitize_windows_path_component(self.org_url.name()));
        } else {
            path.push("org");
            path.push(sanitize_windows_path_component(
                &self.org_url.name().to_ascii_lowercase(),
            ));
        }
        // A work item ID belongs to the organization (the collection on Server).
        // The REST identity still separates the project route, fields, and snapshot.
        CacheKey::from_relative_path(path.join("work-item/get").join(self.id.to_string()))
    }
}

impl InvalidatesOwnCacheKey for AzureDevOpsWorkItemGetRequest<'_> {}

impl AzureDevOpsWorkItemGetRequest<'_> {
    /// Describe a read of one work item before choosing its authentication.
    pub fn plan(
        organization: &AzureDevOpsOrganizationUrl,
        project: Option<&AzureDevOpsProjectArgument<'_>>,
        id: AzureDevOpsWorkItemId,
    ) -> InvocationPlan {
        let plan = InvocationPlan::for_operation::<Self>(
            AzureDevOpsWorkItemGetRequest::REGISTERED_EXECUTABLE_REQUEST
                .descriptor()
                .effects(),
            Vec::new(),
        )
        .with_constraint(organization.clone())
        .with_constraint(id);
        match project {
            Some(project) => plan.with_constraint(project.clone().into_owned()),
            None => plan,
        }
    }
}

impl<'a> ExecutableRequest for AzureDevOpsWorkItemGetRequest<'a> {
    fn invocation_plan(&self) -> Option<InvocationPlan> {
        Some(
            Self::plan(&self.org_url, self.project.as_ref(), self.id)
                .with_constraint(self.auth_selection),
        )
    }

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
    type Output = AzureDevOpsWorkItem;

    fn run<'exec>(self, executor: CloudTerrastodonExecutor) -> ExecutionFuture<'exec, Self::Output>
    where
        Self: 'exec,
        Self::Output: 'exec,
    {
        Box::pin(async move {
            let cache = self.cache_key()?;
            let mut url = AzureDevOpsWorkItemUrl::new(self.org_url, self.id)
                .into_url_with_project(self.project)?;
            url.query_pairs_mut()
                .append_pair("$expand", self.expand.as_str());
            if !self.fields.is_empty() {
                url.query_pairs_mut()
                    .append_pair("fields", &self.fields.join(","));
            }
            if let Some(as_of) = self.as_of {
                url.query_pairs_mut()
                    .append_pair("asOf", &as_of.to_string());
            }
            let id = self.id;
            let request = RestRequest::from_method_and_url(Method::GET, url)?;
            let item = request
                .cache(cache)
                .authentication(self.auth_selection.into())
                .receive_cached::<AzureDevOpsWorkItem>(
                    &executor,
                    CacheOperationOwner::of::<AzureDevOpsWorkItemGetRequest<'static>>(),
                )
                .await?;
            ensure!(
                item.id == id,
                "Work item response did not match the requested ID"
            );
            Ok(Arc::unwrap_or_clone(item))
        })
    }
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsWorkItemGetRequest<'static>);
cloud_terrastodon_registry::register_arbitrary!(AzureDevOpsWorkItemGetRequest<'static>);
cloud_terrastodon_registry_execution::register_executable_request!(
    AzureDevOpsWorkItemGetRequest<'static> => AzureDevOpsWorkItem,
    effects = [Read]
);
