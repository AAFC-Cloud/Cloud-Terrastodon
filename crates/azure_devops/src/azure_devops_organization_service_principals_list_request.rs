use arbitrary::Arbitrary;
use cloud_terrastodon_auth_types::AzureDevOpsAuthSelection;
use cloud_terrastodon_azure_devops_types::AzureDevOpsCollectionResponse;
use cloud_terrastodon_azure_devops_types::AzureDevOpsGraphServicePrincipal;
use cloud_terrastodon_azure_devops_types::AzureDevOpsOrganizationUrl;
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
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;

/// Lists cloud organization service principals through [Azure DevOps Graph Service Principals List](https://learn.microsoft.com/en-us/rest/api/azure/devops/graph/service-principals/list?view=azure-devops-rest-7.1).
#[derive(Debug, Clone, Arbitrary, Facet)]
#[facet(traits(Clone))]
pub struct AzureDevOpsOrganizationServicePrincipalsListRequest {
    pub organization: AzureDevOpsOrganizationUrl,
    pub authentication: AzureDevOpsAuthSelection,
}

impl HasCacheKey for AzureDevOpsOrganizationServicePrincipalsListRequest {
    fn cache_key(&self) -> Result<CacheKey> {
        CacheKey::from_relative_path(PathBuf::from_iter([
            "az/devops/org",
            &sanitize_windows_path_component(
                &self.organization.organization_name()?.to_ascii_lowercase(),
            ),
            "service-principal/list",
        ]))
    }
}

impl InvalidatesOwnCacheKey for AzureDevOpsOrganizationServicePrincipalsListRequest {}

impl Operation for AzureDevOpsOrganizationServicePrincipalsListRequest {
    type Subspace = SingleActionSubspace;
    type Error = eyre::Report;
    type Output = Vec<Arc<AzureDevOpsGraphServicePrincipal>>;

    const OPERATION_SHAPE: &'static Shape = Self::SHAPE;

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
        self.organization.organization_name()?;
        Ok(Some(OperationAuthentication {
            selection: self.authentication.into(),
            target: self.organization.api_url(
                "vssps.dev.azure.com",
                "_apis/graph/serviceprincipals",
                &[],
            )?,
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
            let owner = CacheOperationOwner::of::<Self>();
            let mut principals = Vec::new();
            let mut continuation: Option<MicrosoftContinuationToken> = None;
            let mut seen = BTreeSet::new();
            let mut page_index = 0;
            loop {
                executor.cancellation().bail_if_cancelled()?;
                let mut query = vec![("api-version", "7.1-preview.1")];
                if let Some(token) = &continuation {
                    query.push(("continuationToken", token.as_str()));
                }
                let url = self.organization.api_url(
                    "vssps.dev.azure.com",
                    "_apis/graph/serviceprincipals",
                    &query,
                )?;
                let (response, next_continuation) = RestRequest::from_method_and_url(Method::GET, url)?
                    .cache(pages.join(page_index.to_string())?)
                    .authentication(self.authentication.into())
                    .receive_with_ms_continuation_token_cached::<AzureDevOpsCollectionResponse<Vec<Arc<AzureDevOpsGraphServicePrincipal>>>>(&executor, owner)
                    .await?;
                principals.extend(response.value.iter().cloned());
                let Some(token) = next_continuation else {
                    break;
                };
                ensure!(
                    seen.insert(token.clone()),
                    "Azure DevOps returned a repeated service principal continuation token"
                );
                continuation = Some(token);
                page_index += 1;
            }
            Ok(principals)
        })
    }
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsOrganizationServicePrincipalsListRequest);
cloud_terrastodon_registry::register_arbitrary!(
    AzureDevOpsOrganizationServicePrincipalsListRequest
);
cloud_terrastodon_registry::register_operation!(
    AzureDevOpsOrganizationServicePrincipalsListRequest
);
