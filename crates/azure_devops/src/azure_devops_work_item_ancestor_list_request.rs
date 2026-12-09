use crate::AzureDevOpsWorkItemsGetRequest;
use arbitrary::Arbitrary;
use cloud_terrastodon_auth_types::AzureDevOpsAuthSelection;
use cloud_terrastodon_azure_devops_types::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops_types::AzureDevOpsProjectArgument;
use cloud_terrastodon_azure_devops_types::AzureDevOpsWorkItem;
use cloud_terrastodon_azure_devops_types::AzureDevOpsWorkItemExpand;
use cloud_terrastodon_azure_devops_types::AzureDevOpsWorkItemId;
use cloud_terrastodon_cache::CacheKey;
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
use eyre::Result;
use facet::Facet;
use facet::Shape;
use std::borrow::Cow;
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;

/// Read ancestor context starting with the supplied parent IDs.
///
/// [Work Items Batch](https://learn.microsoft.com/en-us/rest/api/azure/devops/wit/work-items/get-work-items-batch?view=azure-devops-rest-7.1)
/// can omit missing or inaccessible parents, which leaves the accessible part of
/// each tree usable.
#[derive(Debug, Clone, Facet)]
#[facet(traits(Clone))]
pub struct AzureDevOpsWorkItemAncestorListRequest<'a> {
    pub org_url: Cow<'a, AzureDevOpsOrganizationUrl>,
    pub project: AzureDevOpsProjectArgument<'a>,
    pub auth_selection: AzureDevOpsAuthSelection,
    pub parent_ids: Vec<AzureDevOpsWorkItemId>,
}

impl<'a> Arbitrary<'a> for AzureDevOpsWorkItemAncestorListRequest<'static> {
    fn arbitrary(u: &mut arbitrary::Unstructured<'a>) -> arbitrary::Result<Self> {
        Ok(Self {
            org_url: Cow::Owned(u.arbitrary()?),
            project: AzureDevOpsProjectArgument::arbitrary(u)?.into_owned(),
            auth_selection: u.arbitrary()?,
            parent_ids: u.arbitrary()?,
        })
    }
}

impl HasCacheKey for AzureDevOpsWorkItemAncestorListRequest<'_> {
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
        CacheKey::from_relative_path(path.join("work-item/ancestors"))
    }
}

impl InvalidatesOwnCacheKey for AzureDevOpsWorkItemAncestorListRequest<'_> {}

impl Operation for AzureDevOpsWorkItemAncestorListRequest<'_> {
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
            let mut seen = BTreeSet::new();
            let mut pending = self.parent_ids;
            let mut ancestors = Vec::new();
            let mut depth = 0usize;
            loop {
                executor.cancellation().bail_if_cancelled()?;
                pending.sort_unstable();
                pending.retain(|id| seen.insert(*id));
                if pending.is_empty() {
                    break;
                }
                let items = AzureDevOpsWorkItemsGetRequest {
                    org_url: Cow::Borrowed(self.org_url.as_ref()),
                    project: Some(self.project.clone()),
                    auth_selection: self.auth_selection,
                    ids: pending,
                    expand: AzureDevOpsWorkItemExpand::None,
                    fields: AzureDevOpsWorkItemsGetRequest::inventory_fields(),
                    as_of: None,
                }
                .load_available_cached(&executor, key.join(depth.to_string())?)
                .await?;
                pending = items.iter().filter_map(|item| item.fields.parent).collect();
                ancestors.extend(items);
                depth += 1;
            }
            Ok(ancestors)
        })
    }
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsWorkItemAncestorListRequest<'static>);
cloud_terrastodon_registry::register_arbitrary!(AzureDevOpsWorkItemAncestorListRequest<'static>);
cloud_terrastodon_registry::register_operation!(AzureDevOpsWorkItemAncestorListRequest<'static>);
