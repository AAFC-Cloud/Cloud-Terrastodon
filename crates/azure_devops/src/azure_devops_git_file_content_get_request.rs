use arbitrary::Arbitrary;
use cloud_terrastodon_auth_types::AzureDevOpsAuthSelection;
use cloud_terrastodon_azure_devops_types::AzureDevOpsGitBranchName;
use cloud_terrastodon_azure_devops_types::AzureDevOpsGitFileItem;
use cloud_terrastodon_azure_devops_types::AzureDevOpsGitFilePath;
use cloud_terrastodon_azure_devops_types::AzureDevOpsGitObjectType;
use cloud_terrastodon_azure_devops_types::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops_types::AzureDevOpsRepoId;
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
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use facet::Shape;
use reqwest::Method;
use std::borrow::Cow;
use std::path::PathBuf;
use std::sync::Arc;

/// Read a text file through [Git Items Get 7.1](https://learn.microsoft.com/en-us/rest/api/azure/devops/git/items/get?view=azure-devops-rest-7.1).
/// The branch may be omitted to use the repository's service-side default.
#[must_use = "This is a future request, you must .execute it"]
#[derive(Debug, Clone, Facet)]
#[facet(traits(Clone))]
pub struct AzureDevOpsGitFileContentGetRequest<'a> {
    pub org_url: Cow<'a, AzureDevOpsOrganizationUrl>,
    pub repo_id: AzureDevOpsRepoId,
    pub auth_selection: AzureDevOpsAuthSelection,
    pub path: AzureDevOpsGitFilePath,
    pub branch: Option<AzureDevOpsGitBranchName>,
}

impl<'a> Arbitrary<'a> for AzureDevOpsGitFileContentGetRequest<'static> {
    fn arbitrary(input: &mut arbitrary::Unstructured<'a>) -> arbitrary::Result<Self> {
        Ok(Self {
            org_url: Cow::Owned(input.arbitrary()?),
            repo_id: input.arbitrary()?,
            auth_selection: input.arbitrary()?,
            path: input.arbitrary()?,
            branch: input.arbitrary()?,
        })
    }
}

impl HasCacheKey for AzureDevOpsGitFileContentGetRequest<'_> {
    fn cache_key(&self) -> Result<CacheKey> {
        let mut path = PathBuf::from("az/devops");
        if self.org_url.collection_name().is_some() {
            path.push("server");
            path.push(self.org_url.instance_scheme());
            for component in self.org_url.instance_authority_and_path().split('/') {
                path.push(sanitize_windows_path_component(component));
            }
            path.push("org");
            path.push(sanitize_windows_path_component(self.org_url.name()));
        } else {
            path.push("org");
            path.push(sanitize_windows_path_component(
                &self.org_url.name().to_ascii_lowercase(),
            ));
        }
        let file_path = self.path.as_str();
        let readable: String = file_path.trim_start_matches('/').chars().take(24).collect();
        // Git paths are case-sensitive even on Windows, including where names share the prefix.
        let fingerprint = blake3::hash(file_path.as_bytes());
        CacheKey::from_relative_path(
            path.join("repo")
                .join(self.repo_id.to_string())
                .join("file")
                .join(format!(
                    "{}-{fingerprint}",
                    sanitize_windows_path_component(&readable)
                )),
        )
    }
}

impl InvalidatesOwnCacheKey for AzureDevOpsGitFileContentGetRequest<'_> {}

impl Operation for AzureDevOpsGitFileContentGetRequest<'_> {
    type Subspace = SingleActionSubspace;
    type Error = eyre::Report;
    type Output = Arc<AzureDevOpsGitFileItem>;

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
            let mut url = self.org_url.api_url(
                "dev.azure.com",
                &format!("_apis/git/repositories/{}/items", self.repo_id),
                &[
                    ("api-version", "7.1"),
                    ("path", self.path.as_str()),
                    ("$format", "json"),
                    ("includeContent", "true"),
                ],
            )?;
            let key = self.cache_key()?;
            let key = match &self.branch {
                Some(branch) => {
                    url.query_pairs_mut()
                        .append_pair("versionDescriptor.versionType", "branch")
                        .append_pair("versionDescriptor.version", branch.as_str());
                    key.join("branch")?
                        .join(blake3::hash(branch.as_str().as_bytes()).to_hex().as_str())?
                }
                None => key.join("default-branch")?,
            };
            RestRequest::from_method_and_url(Method::GET, url)?
                .authentication(self.auth_selection.into())
                .cache(key)
                .receive_with_validator_cached(
                    move |item: &AzureDevOpsGitFileItem| {
                        ensure!(
                            item.path == self.path,
                            "Git Items returned a different path than requested"
                        );
                        ensure!(
                            item.git_object_type == AzureDevOpsGitObjectType::Blob
                                && item.content.is_some(),
                            "Azure DevOps did not return text content for {}",
                            self.path
                        );
                        Ok(())
                    },
                    &executor,
                    CacheOperationOwner::of::<AzureDevOpsGitFileContentGetRequest<'static>>(),
                )
                .await
        })
    }
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsGitFileContentGetRequest<'static>);
cloud_terrastodon_registry::register_arbitrary!(AzureDevOpsGitFileContentGetRequest<'static>);
cloud_terrastodon_registry::register_operation!(AzureDevOpsGitFileContentGetRequest<'static>);
