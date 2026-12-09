use arbitrary::Arbitrary;
use cloud_terrastodon_auth_types::AzureDevOpsAuthSelection;
use cloud_terrastodon_azure_devops_types::AzureDevOpsBuildId;
use cloud_terrastodon_azure_devops_types::AzureDevOpsBuildLog;
use cloud_terrastodon_azure_devops_types::AzureDevOpsBuildLogId;
use cloud_terrastodon_azure_devops_types::AzureDevOpsBuildUrl;
use cloud_terrastodon_azure_devops_types::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops_types::AzureDevOpsProjectArgument;
use cloud_terrastodon_azure_devops_types::AzureDevOpsProjectId;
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
use cloud_terrastodon_rest::RequestHeaders;
use cloud_terrastodon_rest::RestRequest;
use facet::Facet;
use facet::Shape;
use reqwest::Method;
use std::borrow::Cow;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

/// Read one build log in its plain-text representation.
/// [Azure DevOps Get Build Log 7.1](https://learn.microsoft.com/en-us/rest/api/azure/devops/build/builds/get-build-log?view=azure-devops-rest-7.1)
#[must_use = "This is a future request, you must .execute it"]
#[derive(Debug, Clone, Facet)]
#[facet(traits(Clone))]
pub struct AzureDevOpsBuildLogGetRequest<'a> {
    pub org_url: Cow<'a, AzureDevOpsOrganizationUrl>,
    pub project: AzureDevOpsProjectArgument<'a>,
    pub auth_selection: AzureDevOpsAuthSelection,
    pub build_id: AzureDevOpsBuildId,
    pub log_id: AzureDevOpsBuildLogId,
}

impl<'a> Arbitrary<'a> for AzureDevOpsBuildLogGetRequest<'static> {
    fn arbitrary(u: &mut arbitrary::Unstructured<'a>) -> arbitrary::Result<Self> {
        Ok(Self {
            org_url: Cow::Owned(u.arbitrary()?),
            project: AzureDevOpsProjectArgument::arbitrary(u)?.into_owned(),
            auth_selection: u.arbitrary()?,
            build_id: u.arbitrary()?,
            log_id: u.arbitrary()?,
        })
    }
}

impl HasCacheKey for AzureDevOpsBuildLogGetRequest<'_> {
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
        }
        path.push("org");
        path.push(sanitize_windows_path_component(
            &self.org_url.name().to_ascii_lowercase(),
        ));
        let project = match &self.project {
            AzureDevOpsProjectArgument::Id(id) => id.to_string(),
            AzureDevOpsProjectArgument::Name(name) => {
                let name = name.to_string().to_ascii_lowercase();
                let encoded = sanitize_windows_path_component(&name);
                if name.parse::<AzureDevOpsProjectId>().is_ok() {
                    format!("name={encoded}")
                } else {
                    encoded
                }
            }
        };
        let key = CacheKey::from_relative_path(
            path.join("project")
                .join(project)
                .join("build")
                .join(self.build_id.to_string())
                .join("log"),
        )?
        .join(self.log_id.to_string())?;
        // A run can change while it is in progress, and Azure DevOps can rerun stages.
        Ok(CacheKey {
            valid_for: Duration::from_secs(30),
            ..key
        })
    }
}

impl Operation for AzureDevOpsBuildLogGetRequest<'_> {
    type Subspace = SingleActionSubspace;
    type Error = eyre::Report;
    type Output = Arc<AzureDevOpsBuildLog>;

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
            let mut url = AzureDevOpsBuildUrl::new(&self.org_url, &self.project, self.build_id)?
                .into_url()?;
            url.path_segments_mut()
                .map_err(|()| {
                    eyre::eyre!(
                        "Azure DevOps build URL does not support hierarchical path segments"
                    )
                })?
                .push("logs")
                .push(&self.log_id.to_string());
            let request = RestRequest::from_method_and_url(Method::GET, url)?
                .headers(RequestHeaders::from_header("accept", "text/plain")?)
                .cache(self.cache_key()?)
                .authentication(self.auth_selection.into());
            let text = request
                .receive_plain_text_cached(
                    &executor,
                    CacheOperationOwner::of::<AzureDevOpsBuildLogGetRequest<'static>>(),
                )
                .await?;
            Ok(Arc::new(AzureDevOpsBuildLog {
                build_id: self.build_id,
                id: self.log_id,
                text,
            }))
        })
    }
}

impl InvalidatesOwnCacheKey for AzureDevOpsBuildLogGetRequest<'_> {}

cloud_terrastodon_registry::register_thing!(AzureDevOpsBuildLogGetRequest<'static>);
cloud_terrastodon_registry::register_arbitrary!(AzureDevOpsBuildLogGetRequest<'static>);
cloud_terrastodon_registry::register_operation!(AzureDevOpsBuildLogGetRequest<'static>);
