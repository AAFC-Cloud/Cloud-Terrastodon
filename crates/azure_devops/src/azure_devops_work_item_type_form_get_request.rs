use arbitrary::Arbitrary;
use cloud_terrastodon_auth_types::AzureDevOpsAuthSelection;
use cloud_terrastodon_azure_devops_types::AzureDevOpsCollectionResponse;
use cloud_terrastodon_azure_devops_types::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops_types::AzureDevOpsProcess;
use cloud_terrastodon_azure_devops_types::AzureDevOpsProcessWorkItemField;
use cloud_terrastodon_azure_devops_types::AzureDevOpsProcessWorkItemType;
use cloud_terrastodon_azure_devops_types::AzureDevOpsProjectArgument;
use cloud_terrastodon_azure_devops_types::AzureDevOpsWorkItemForm;
use cloud_terrastodon_azure_devops_types::AzureDevOpsWorkItemType;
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
use cloud_terrastodon_rest::RestResponseBody;
use eyre::Result;
use eyre::bail;
use facet::Facet;
use facet::Shape;
use reqwest::Method;
use std::borrow::Cow;
use std::path::PathBuf;
use tracing::debug;

/// Reads the inherited work-item layout and field definitions for an explicit project.
///
/// The [process inventory](https://learn.microsoft.com/en-us/rest/api/azure/devops/processes/processes/list?view=azure-devops-rest-7.1)
/// identifies the process for the project. Its [work item types](https://learn.microsoft.com/en-us/rest/api/azure/devops/processes/work-item-types/list?view=azure-devops-rest-7.1)
/// supply the canonical type reference, presentation and layout. [Process fields](https://learn.microsoft.com/en-us/rest/api/azure/devops/processes/fields/list?view=azure-devops-rest-7.1)
/// provide data types and validation metadata for that form.
#[derive(Debug, Clone, Facet)]
#[facet(traits(Clone))]
pub struct AzureDevOpsWorkItemTypeFormGetRequest<'a> {
    pub org_url: Cow<'a, AzureDevOpsOrganizationUrl>,
    pub project: AzureDevOpsProjectArgument<'a>,
    pub auth_selection: AzureDevOpsAuthSelection,
    pub name: AzureDevOpsWorkItemType,
}

impl<'a> Arbitrary<'a> for AzureDevOpsWorkItemTypeFormGetRequest<'static> {
    fn arbitrary(u: &mut arbitrary::Unstructured<'a>) -> arbitrary::Result<Self> {
        Ok(Self {
            org_url: Cow::Owned(u.arbitrary()?),
            project: u.arbitrary::<AzureDevOpsProjectArgument<'static>>()?,
            auth_selection: u.arbitrary()?,
            name: u.arbitrary()?,
        })
    }
}

impl HasCacheKey for AzureDevOpsWorkItemTypeFormGetRequest<'_> {
    fn cache_key(&self) -> Result<CacheKey> {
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
        path.push("project");
        match &self.project {
            AzureDevOpsProjectArgument::Id(id) => {
                path.push("id");
                path.push(id.to_string());
            }
            AzureDevOpsProjectArgument::Name(name) => {
                path.push("name");
                path.push(sanitize_windows_path_component(
                    &name.to_string().to_ascii_lowercase(),
                ));
            }
        }
        CacheKey::from_relative_path(path.join("work-item/type/form"))
    }
}

impl InvalidatesOwnCacheKey for AzureDevOpsWorkItemTypeFormGetRequest<'_> {}

impl Operation for AzureDevOpsWorkItemTypeFormGetRequest<'_> {
    type Subspace = SingleActionSubspace;
    type Error = eyre::Report;
    type Output = AzureDevOpsWorkItemForm;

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
            let cache = self.cache_key()?;
            let owner = CacheOperationOwner::of::<AzureDevOpsWorkItemTypeFormGetRequest<'static>>();
            let processes = RestRequest::from_method_and_url(
                Method::GET,
                self.org_url.api_url(
                    "dev.azure.com",
                    "_apis/work/processes",
                    &[("api-version", "7.1"), ("$expand", "projects")],
                )?,
            )?
            .cache(cache.join("processes")?)
            .authentication(self.auth_selection.into())
            .receive_cached::<AzureDevOpsCollectionResponse<Vec<AzureDevOpsProcess>>>(
                &executor, owner,
            )
            .await?;
            executor.cancellation().bail_if_cancelled()?;
            let Some(process) = processes.value.iter().find(|process| {
                process
                    .projects
                    .iter()
                    .flatten()
                    .any(|project| match &self.project {
                        AzureDevOpsProjectArgument::Id(id) => project.id == *id.as_ref(),
                        AzureDevOpsProjectArgument::Name(name) => project
                            .name
                            .as_ref()
                            .eq_ignore_ascii_case(name.as_ref().as_ref()),
                    })
            }) else {
                bail!(
                    "Project {} is not listed under an available work item process",
                    self.project
                );
            };
            let types_path = format!("_apis/work/processes/{}/workItemTypes", process.type_id);
            let types = RestRequest::from_method_and_url(
                Method::GET,
                self.org_url.api_url(
                    "dev.azure.com",
                    &types_path,
                    &[("api-version", "7.1"), ("$expand", "layout")],
                )?,
            )?
            .cache(cache.join("types")?)
            .authentication(self.auth_selection.into())
            .receive_cached::<AzureDevOpsCollectionResponse<Vec<AzureDevOpsProcessWorkItemType>>>(
                &executor, owner,
            )
            .await?;
            executor.cancellation().bail_if_cancelled()?;
            let Some(work_item_type) = types.value.iter().find(|definition| {
                definition.reference_name.eq_ignore_ascii_case(&self.name)
                    || definition.name.eq_ignore_ascii_case(&self.name)
            }) else {
                bail!(
                    "Work item type {} is not in the project's process",
                    self.name
                );
            };
            let mut fields_url =
                self.org_url
                    .api_url("dev.azure.com", &types_path, &[("api-version", "7.1")])?;
            fields_url
                .path_segments_mut()
                .map_err(|_| eyre::eyre!("Invalid work item type fields URL"))?
                .push(work_item_type.reference_name.as_ref())
                .push("fields");
            let fields = RestRequest::from_method_and_url(Method::GET, fields_url)?
                .cache(cache.join("fields")?.join(sanitize_windows_path_component(
                    work_item_type.reference_name.as_ref(),
                ))?)
                .authentication(self.auth_selection.into())
                .receive_cached::<AzureDevOpsCollectionResponse<Vec<AzureDevOpsProcessWorkItemField>>>(
                    &executor, owner,
                )
                .await?;
            executor.cancellation().bail_if_cancelled()?;
            let icon_svg = if let Some(icon) = &work_item_type.icon {
                let mut url = self.org_url.api_url(
                    "dev.azure.com",
                    "_apis/wit/workItemIcons",
                    &[("api-version", "7.1")],
                )?;
                url.path_segments_mut()
                    .map_err(|_| eyre::eyre!("Invalid work item icon URL"))?
                    .push(icon);
                if let Some(color) = &work_item_type.color {
                    url.query_pairs_mut().append_pair("color", color);
                }
                let icon = RestRequest::from_method_and_url(Method::GET, url)?
                    .cache(
                        cache
                            .join("icons")?
                            .join(sanitize_windows_path_component(icon))?,
                    )
                    .authentication(self.auth_selection.into())
                    .headers(RequestHeaders::from_header("accept", "image/svg+xml")?)
                    .receive_raw_cached(&executor, owner)
                    .await;
                executor.cancellation().bail_if_cancelled()?;
                match icon {
                    Ok(icon)
                        if icon.header("content-type").is_some_and(|media_type| {
                            media_type.split(';').next().is_some_and(|value| {
                                value.trim().eq_ignore_ascii_case("image/svg+xml")
                            })
                        }) =>
                    {
                        match &icon.body {
                            RestResponseBody::Text(svg) => Some(svg.clone()),
                            RestResponseBody::Json(_) => None,
                        }
                    }
                    Ok(_) => None,
                    Err(error) => {
                        debug!(%error, "Could not load the Azure DevOps work item icon");
                        None
                    }
                }
            } else {
                None
            };
            Ok(AzureDevOpsWorkItemForm {
                work_item_type: work_item_type.clone(),
                fields: fields.value.clone(),
                icon_svg,
            })
        })
    }
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsWorkItemTypeFormGetRequest<'static>);
cloud_terrastodon_registry::register_arbitrary!(AzureDevOpsWorkItemTypeFormGetRequest<'static>);
cloud_terrastodon_registry::register_operation!(AzureDevOpsWorkItemTypeFormGetRequest<'static>);
