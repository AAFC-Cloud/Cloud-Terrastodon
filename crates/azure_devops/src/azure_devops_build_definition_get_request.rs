use arbitrary::Arbitrary;
use cloud_terrastodon_auth_types::AzureDevOpsAuthSelection;
use cloud_terrastodon_azure_devops_types::AzureDevOpsBuildDefinition;
use cloud_terrastodon_azure_devops_types::AzureDevOpsBuildDefinitionId;
use cloud_terrastodon_azure_devops_types::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops_types::AzureDevOpsProjectArgument;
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
#[cfg(test)]
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use facet::Shape;
use reqwest::Method;
use reqwest::Url;
use std::borrow::Cow;
use std::path::PathBuf;
use std::sync::Arc;

/// A cached request for one complete build definition, optionally at a revision.
///
/// Unlike the list endpoint's references, this returns the definition's process
/// and repository configuration. Omitting `revision` selects its latest version.
/// Use `with_invalidation(true)` to refresh the selected definition: invalidation
/// clears its latest and revision entries in this project, including modern and
/// legacy cloud URL aliases. Project ID and name selectors remain distinct scopes.
///
/// See Microsoft's [Definitions Get API](https://learn.microsoft.com/en-us/rest/api/azure/devops/build/definitions/get?view=azure-devops-rest-7.1).
#[must_use = "This is a future request, you must .execute it"]
#[derive(Debug, Clone, Facet)]
#[facet(traits(Clone))]
pub struct AzureDevOpsBuildDefinitionGetRequest<'a> {
    pub org_url: Cow<'a, AzureDevOpsOrganizationUrl>,
    /// Project ID or name.
    pub project: AzureDevOpsProjectArgument<'a>,
    pub auth_selection: AzureDevOpsAuthSelection,
    pub definition_id: AzureDevOpsBuildDefinitionId,
    /// The revision to retrieve; `None` retrieves the latest definition.
    pub revision: Option<i32>,
}

impl<'a> Arbitrary<'a> for AzureDevOpsBuildDefinitionGetRequest<'static> {
    fn arbitrary(u: &mut arbitrary::Unstructured<'a>) -> arbitrary::Result<Self> {
        Ok(Self {
            org_url: Cow::Owned(AzureDevOpsOrganizationUrl::arbitrary(u)?),
            project: AzureDevOpsProjectArgument::arbitrary(u)?.into_owned(),
            auth_selection: AzureDevOpsAuthSelection::arbitrary(u)?,
            definition_id: u.arbitrary()?,
            revision: u.arbitrary()?,
        })
    }
}

impl HasCacheKey for AzureDevOpsBuildDefinitionGetRequest<'_> {
    fn cache_key(&self) -> eyre::Result<CacheKey> {
        let mut path = PathBuf::from("az/devops");
        if self.org_url.collection_name().is_some() {
            // Preserve the Server instance scheme, authority and path prefix.
            path.push("server");
            path.push(self.org_url.instance_scheme());
            for segment in self.org_url.instance_authority_and_path().split('/') {
                path.push(sanitize_windows_path_component(segment));
            }
            path.push("org");
            path.push(sanitize_windows_path_component(self.org_url.name()));
        } else {
            // Modern and legacy URLs share the same readable cloud scope.
            path.push("org");
            path.push(sanitize_windows_path_component(
                &self.org_url.name().to_ascii_lowercase(),
            ));
        }
        let project = match &self.project {
            AzureDevOpsProjectArgument::Id(id) => id.to_string(),
            AzureDevOpsProjectArgument::Name(name) => {
                let name = name.to_string().to_ascii_lowercase();
                let encoded = sanitize_windows_path_component(&name);
                if name
                    .parse::<cloud_terrastodon_azure_devops_types::AzureDevOpsProjectId>()
                    .is_ok()
                {
                    // '=' is forbidden in project names, distinguishing names
                    // that resemble UUIDs from actual project ID selectors.
                    format!("name={encoded}")
                } else {
                    encoded
                }
            }
        };
        CacheKey::from_relative_path(
            path.join("project")
                .join(project)
                .join("build")
                .join("definition/show")
                .join(self.definition_id.to_string()),
        )
    }
}

impl Operation for AzureDevOpsBuildDefinitionGetRequest<'_> {
    type Subspace = SingleActionSubspace;
    type Error = eyre::Report;
    type Output = Arc<AzureDevOpsBuildDefinition>;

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
            let mut url = Url::parse(&self.org_url.to_string())?;
            url.path_segments_mut()
                .map_err(|()| {
                    eyre::eyre!(
                        "Azure DevOps organization URL does not support hierarchical path segments"
                    )
                })?
                .pop_if_empty()
                .push(&self.project.to_string())
                .extend(["_apis", "build", "definitions"])
                .push(&self.definition_id.to_string());
            url.query_pairs_mut().append_pair("api-version", "7.1");
            // Keep revision variants beneath this definition's invalidation root.
            let cache_key = if let Some(revision) = self.revision {
                url.query_pairs_mut()
                    .append_pair("revision", &revision.to_string());
                self.cache_key()?
                    .join("revision")?
                    .join(revision.to_string())?
            } else {
                self.cache_key()?.join("latest")?
            };
            let request = RestRequest::from_method_and_url(Method::GET, url)?
                .cache(cache_key)
                .authentication(self.auth_selection.into());
            let definition_id = self.definition_id;
            request
                .receive_with_validator_cached(
                    move |definition: &AzureDevOpsBuildDefinition| {
                        ensure!(
                            definition.id == definition_id,
                            "Build definition response did not match the requested ID"
                        );
                        Ok(())
                    },
                    &executor,
                    CacheOperationOwner::of::<AzureDevOpsBuildDefinitionGetRequest<'static>>(),
                )
                .await
        })
    }
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsBuildDefinitionGetRequest<'static>);
cloud_terrastodon_registry::register_arbitrary!(AzureDevOpsBuildDefinitionGetRequest<'static>);
cloud_terrastodon_registry::register_operation!(AzureDevOpsBuildDefinitionGetRequest<'static>);

impl InvalidatesOwnCacheKey for AzureDevOpsBuildDefinitionGetRequest<'_> {}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn definition_refresh_scope_covers_revisions_and_url_aliases_but_isolates_resources()
    -> Result<()> {
        let mut request = AzureDevOpsBuildDefinitionGetRequest {
            org_url: Cow::Owned("https://dev.azure.com/synthetic".parse()?),
            project: "Synthetic project".parse()?,
            auth_selection: crate::test_executor::authentication_selection(),
            definition_id: AzureDevOpsBuildDefinitionId::new(42)?,
            revision: None,
        };
        let key = request.cache_key().unwrap();
        assert_eq!(
            key.scope.components().iter().collect::<PathBuf>(),
            PathBuf::from(
                "az/devops/org/synthetic/project/synthetic%20project/build/definition/show/42"
            )
        );

        request.revision = Some(3);
        assert_eq!(request.cache_key().unwrap(), key);
        request.org_url = Cow::Owned("https://synthetic.visualstudio.com".parse()?);
        assert_eq!(request.cache_key().unwrap(), key);

        request.definition_id = AzureDevOpsBuildDefinitionId::new(43)?;
        assert!(
            !request
                .cache_key()
                .unwrap()
                .scope
                .components()
                .iter()
                .collect::<PathBuf>()
                .starts_with(key.scope.components().iter().collect::<PathBuf>())
        );
        request.definition_id = AzureDevOpsBuildDefinitionId::new(42)?;
        request.project = "Other project".parse()?;
        assert!(
            !request
                .cache_key()
                .unwrap()
                .scope
                .components()
                .iter()
                .collect::<PathBuf>()
                .starts_with(key.scope.components().iter().collect::<PathBuf>())
        );
        request.project = "Synthetic project".parse()?;
        request.org_url = Cow::Owned("https://dev.azure.com/other-synthetic".parse()?);
        assert!(
            !request
                .cache_key()
                .unwrap()
                .scope
                .components()
                .iter()
                .collect::<PathBuf>()
                .starts_with(key.scope.components().iter().collect::<PathBuf>())
        );
        Ok(())
    }
}

cloud_terrastodon_registry_execution::register_runtime_test!(
    AzureDevOpsBuildDefinitionGetRequest<'static>,
    name = "azure-devops-build-definition-get",
    cached
);
