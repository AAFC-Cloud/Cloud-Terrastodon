use arbitrary::Arbitrary;
use cloud_terrastodon_auth_types::AzureDevOpsAuthSelection;
use cloud_terrastodon_azure_devops_types::AzureDevOpsAccessControlList;
use cloud_terrastodon_azure_devops_types::AzureDevOpsBuildDefinitionId;
use cloud_terrastodon_azure_devops_types::AzureDevOpsBuildDefinitionSecurityEntry;
use cloud_terrastodon_azure_devops_types::AzureDevOpsBuildDefinitionSecurityReport;
use cloud_terrastodon_azure_devops_types::AzureDevOpsCollectionResponse;
use cloud_terrastodon_azure_devops_types::AzureDevOpsIdentityDisplayName;
use cloud_terrastodon_azure_devops_types::AzureDevOpsLegacyIdentityDescriptor;
use cloud_terrastodon_azure_devops_types::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops_types::AzureDevOpsProjectId;
use cloud_terrastodon_azure_devops_types::AzureDevOpsSecurityIdentity;
use cloud_terrastodon_azure_devops_types::AzureDevOpsSecurityNamespace;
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
use eyre::OptionExt;
use eyre::Result;
use facet::Facet;
use facet::Shape;
use reqwest::Method;
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::path::PathBuf;
use tracing::debug;

/// Read the [Build namespace](https://learn.microsoft.com/en-us/azure/devops/organizations/security/namespace-reference?view=azure-devops#object-level-namespaces-and-permissions)
/// entries for the pipeline and inherited project scope through [Access Control Lists Query 7.1](https://learn.microsoft.com/en-us/rest/api/azure/devops/security/access-control-lists/query?view=azure-devops-rest-7.1).
#[must_use = "This is a future request, you must .execute it"]
#[derive(Debug, Clone, Facet)]
#[facet(traits(Clone))]
pub struct AzureDevOpsBuildDefinitionSecurityRequest<'a> {
    pub org_url: Cow<'a, AzureDevOpsOrganizationUrl>,
    pub project_id: AzureDevOpsProjectId,
    pub auth_selection: AzureDevOpsAuthSelection,
    pub definition_id: AzureDevOpsBuildDefinitionId,
}

impl<'a> Arbitrary<'a> for AzureDevOpsBuildDefinitionSecurityRequest<'static> {
    fn arbitrary(input: &mut arbitrary::Unstructured<'a>) -> arbitrary::Result<Self> {
        Ok(Self {
            org_url: Cow::Owned(input.arbitrary()?),
            project_id: input.arbitrary()?,
            auth_selection: input.arbitrary()?,
            definition_id: input.arbitrary()?,
        })
    }
}

impl HasCacheKey for AzureDevOpsBuildDefinitionSecurityRequest<'_> {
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
            path.join("project")
                .join(self.project_id.to_string())
                .join("build/definition")
                .join(self.definition_id.to_string())
                .join("security"),
        )
    }
}

impl InvalidatesOwnCacheKey for AzureDevOpsBuildDefinitionSecurityRequest<'_> {}

impl Operation for AzureDevOpsBuildDefinitionSecurityRequest<'_> {
    type Subspace = SingleActionSubspace;
    type Error = eyre::Report;
    type Output = AzureDevOpsBuildDefinitionSecurityReport;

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
            const BUILD_NAMESPACE: &str = "33344d9c-fc72-4d6f-aba5-fa317101a7e9";
            let key = self.cache_key()?;
            let owner =
                CacheOperationOwner::of::<AzureDevOpsBuildDefinitionSecurityRequest<'static>>();
            let url = self.org_url.api_url(
                "dev.azure.com",
                &format!("_apis/securitynamespaces/{BUILD_NAMESPACE}"),
                &[("api-version", "7.1")],
            )?;
            let namespaces = RestRequest::from_method_and_url(Method::GET, url)?
                .authentication(self.auth_selection.into())
                .cache(key.join("namespace")?)
                .receive_cached::<AzureDevOpsCollectionResponse<Vec<AzureDevOpsSecurityNamespace>>>(
                    &executor, owner,
                )
                .await?;
            let namespace = namespaces
                .value
                .iter()
                .find(|namespace| namespace.name == "Build")
                .ok_or_eyre("Azure DevOps did not return the Build security namespace")?;
            let project_token = self.project_id.to_string();
            let token = format!("{project_token}/{}", self.definition_id);
            let mut inherit_permissions = None;
            let mut entries = Vec::new();
            for (scope_key, scope) in [("pipeline", &token), ("project", &project_token)] {
                executor.cancellation().bail_if_cancelled()?;
                if scope == &project_token && inherit_permissions == Some(false) {
                    break;
                }
                let url = self.org_url.api_url(
                    "dev.azure.com",
                    &format!("_apis/accesscontrollists/{BUILD_NAMESPACE}"),
                    &[
                        ("api-version", "7.1"),
                        ("recurse", "false"),
                        ("token", scope),
                    ],
                )?;
                let result = RestRequest::from_method_and_url(Method::GET, url)?
                    .authentication(self.auth_selection.into())
                    .cache(key.join(scope_key)?)
                    .receive_cached::<AzureDevOpsCollectionResponse<Vec<AzureDevOpsAccessControlList>>>(&executor, owner)
                    .await?;
                if let Some(acl) = result
                    .value
                    .iter()
                    .find(|acl| acl.token.eq_ignore_ascii_case(scope))
                {
                    if scope == &token {
                        inherit_permissions = Some(acl.inherit_permissions);
                    }
                    entries.extend(acl.aces_dictionary.values().map(|entry| {
                        AzureDevOpsBuildDefinitionSecurityEntry {
                            identity: entry.descriptor.clone(),
                            display_name: None,
                            scope: acl.token.clone(),
                            allow: namespace.action_names(entry.allow),
                            deny: namespace.action_names(entry.deny),
                        }
                    }));
                }
            }
            let descriptors = entries
                .iter()
                .map(|entry| &entry.identity)
                .filter(|descriptor| !descriptor.0.is_empty() && !descriptor.0.contains(','))
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect::<Vec<_>>();
            let mut names = BTreeMap::<
                AzureDevOpsLegacyIdentityDescriptor,
                AzureDevOpsIdentityDisplayName,
            >::new();
            for batch in descriptors.chunks(12) {
                executor.cancellation().bail_if_cancelled()?;
                let descriptors = batch
                    .iter()
                    .map(|descriptor| descriptor.0.as_str())
                    .collect::<Vec<_>>()
                    .join(",");
                let url = self.org_url.api_url(
                    "vssps.dev.azure.com",
                    "_apis/identities",
                    &[("api-version", "7.1"), ("descriptors", &descriptors)],
                )?;
                let result = RestRequest::from_method_and_url(Method::GET, url)?
                    .authentication(self.auth_selection.into())
                    .cache(key.join("identity")?.join(blake3::hash(descriptors.as_bytes()).to_hex().as_str())?)
                    .receive_cached::<AzureDevOpsCollectionResponse<Vec<AzureDevOpsSecurityIdentity>>>(&executor, owner)
                    .await;
                executor.cancellation().bail_if_cancelled()?;
                match result {
                    Ok(result) => names.extend(result.value.iter().map(|identity| {
                        (
                            identity.descriptor.clone(),
                            identity
                                .custom_display_name
                                .as_ref()
                                .unwrap_or(&identity.provider_display_name)
                                .clone(),
                        )
                    })),
                    Err(error) => {
                        // Keep the permission entries even if the credential cannot read identity metadata.
                        debug!(error = %error, "Azure DevOps pipeline security identities could not be resolved");
                    }
                }
            }
            for entry in &mut entries {
                entry.display_name = names.get(&entry.identity).cloned();
            }
            Ok(AzureDevOpsBuildDefinitionSecurityReport {
                token,
                inherit_permissions,
                entries,
            })
        })
    }
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsBuildDefinitionSecurityRequest<'static>);
cloud_terrastodon_registry::register_arbitrary!(AzureDevOpsBuildDefinitionSecurityRequest<'static>);
cloud_terrastodon_registry::register_operation!(
    AzureDevOpsBuildDefinitionSecurityRequest<'static>
);
