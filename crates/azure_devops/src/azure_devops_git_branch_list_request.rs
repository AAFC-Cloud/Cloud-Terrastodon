use arbitrary::Arbitrary;
use cloud_terrastodon_auth_types::AzureDevOpsAuthSelection;
use cloud_terrastodon_azure_devops_types::AzureDevOpsCollectionResponse;
use cloud_terrastodon_azure_devops_types::AzureDevOpsGitBranchName;
use cloud_terrastodon_azure_devops_types::AzureDevOpsGitBranchRef;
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
use cloud_terrastodon_rest::MicrosoftContinuationToken;
use cloud_terrastodon_rest::RestRequest;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use facet::Shape;
use reqwest::Method;
use std::borrow::Cow;
use std::collections::BTreeSet;
use std::path::PathBuf;

/// List all branches through [Git Refs List 7.1](https://learn.microsoft.com/en-us/rest/api/azure/devops/git/refs/list?view=azure-devops-rest-7.1).
/// Uses the repository UUID within the organization so a pipeline can reference a
/// source repository in another project without guessing its project name.
#[must_use = "This is a future request, you must .execute it"]
#[derive(Debug, Clone, Facet)]
#[facet(traits(Clone))]
pub struct AzureDevOpsGitBranchListRequest<'a> {
    pub org_url: Cow<'a, AzureDevOpsOrganizationUrl>,
    pub repo_id: AzureDevOpsRepoId,
    pub auth_selection: AzureDevOpsAuthSelection,
}

impl<'a> Arbitrary<'a> for AzureDevOpsGitBranchListRequest<'static> {
    fn arbitrary(input: &mut arbitrary::Unstructured<'a>) -> arbitrary::Result<Self> {
        Ok(Self {
            org_url: Cow::Owned(input.arbitrary()?),
            repo_id: input.arbitrary()?,
            auth_selection: input.arbitrary()?,
        })
    }
}

impl HasCacheKey for AzureDevOpsGitBranchListRequest<'_> {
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
        CacheKey::from_relative_path(
            path.join("repo")
                .join(self.repo_id.to_string())
                .join("branch/list"),
        )
    }
}

impl InvalidatesOwnCacheKey for AzureDevOpsGitBranchListRequest<'_> {}

impl Operation for AzureDevOpsGitBranchListRequest<'_> {
    type Subspace = SingleActionSubspace;
    type Error = eyre::Report;
    type Output = Vec<AzureDevOpsGitBranchName>;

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
            let pages = self.cache_key()?.join("pages")?;
            let owner = CacheOperationOwner::of::<AzureDevOpsGitBranchListRequest<'static>>();
            let url = self.org_url.api_url(
                "dev.azure.com",
                &format!("_apis/git/repositories/{}/refs", self.repo_id),
                &[
                    ("api-version", "7.1"),
                    ("filter", "heads/"),
                    ("$top", "1000"),
                ],
            )?;
            let mut branches = BTreeSet::new();
            let mut continuation: Option<MicrosoftContinuationToken> = None;
            let mut seen = BTreeSet::new();
            let mut page_index = 0;
            loop {
                executor.cancellation().bail_if_cancelled()?;
                let mut page_url = url.clone();
                if let Some(token) = &continuation {
                    page_url
                        .query_pairs_mut()
                        .append_pair("continuationToken", token.as_str());
                }
                let (page, next) = RestRequest::from_method_and_url(Method::GET, page_url)?
                    .authentication(self.auth_selection.into())
                    .cache(pages.join(page_index.to_string())?)
                    .receive_with_ms_continuation_token_cached::<AzureDevOpsCollectionResponse<Vec<AzureDevOpsGitBranchRef>>>(&executor, owner)
                    .await?;
                for reference in &page.value {
                    ensure!(
                        reference.name.starts_with("refs/heads/"),
                        "Expected a Git branch reference, got {:?}",
                        reference.name
                    );
                    branches.insert(reference.name.parse()?);
                }
                let Some(token) = next else {
                    break;
                };
                ensure!(
                    seen.insert(token.clone()),
                    "Azure DevOps returned a repeated Git refs continuation token"
                );
                continuation = Some(token);
                page_index += 1;
            }
            Ok(branches.into_iter().collect())
        })
    }
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsGitBranchListRequest<'static>);
cloud_terrastodon_registry::register_arbitrary!(AzureDevOpsGitBranchListRequest<'static>);
cloud_terrastodon_registry::register_operation!(AzureDevOpsGitBranchListRequest<'static>);
