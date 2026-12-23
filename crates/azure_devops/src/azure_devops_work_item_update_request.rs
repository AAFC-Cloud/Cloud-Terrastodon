use crate::AzureDevOpsProjectWorkItemListRequest;
use crate::AzureDevOpsProjectsListRequest;
use crate::AzureDevOpsWorkItemGetRequest;
use arbitrary::Arbitrary;
use cloud_terrastodon_auth_types::AzureDevOpsAuthSelection;
use cloud_terrastodon_azure_devops_types::AzureDevOpsJsonPatch;
use cloud_terrastodon_azure_devops_types::AzureDevOpsJsonPatchOperation;
use cloud_terrastodon_azure_devops_types::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops_types::AzureDevOpsProjectArgument;
use cloud_terrastodon_azure_devops_types::AzureDevOpsWorkItem;
use cloud_terrastodon_azure_devops_types::AzureDevOpsWorkItemExpand;
use cloud_terrastodon_azure_devops_types::AzureDevOpsWorkItemId;
use cloud_terrastodon_azure_devops_types::AzureDevOpsWorkItemUrl;
use cloud_terrastodon_azure_types::ArbitraryJson;
use cloud_terrastodon_cache::CacheKey;
use cloud_terrastodon_cache::HasCacheKey;
use cloud_terrastodon_cache::InvalidatesOwnCacheKey;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::Operation;
use cloud_terrastodon_execution::OperationAuthentication;
use cloud_terrastodon_execution::Peek;
use cloud_terrastodon_execution::action_subspace_ref;
use cloud_terrastodon_pathing::sanitize_windows_path_component;
use cloud_terrastodon_registry::ActionSubspaceSpec;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::SingleActionSubspace;
use cloud_terrastodon_rest::RequestHeaders;
use cloud_terrastodon_rest::RestRequest;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use facet::Shape;
use reqwest::Method;
use std::borrow::Cow;
use std::path::PathBuf;
use std::time::Duration;
use tracing::warn;

/// [Update a work item](https://learn.microsoft.com/en-us/rest/api/azure/devops/wit/work-items/update?view=azure-devops-rest-7.1) with JSON Patch and return the resulting record.
/// Supply `if_rev` when updating a previously read snapshot to reject intervening changes.
#[must_use = "This request does nothing until executed"]
#[derive(Debug, Clone, Facet)]
#[facet(traits(Clone))]
pub struct AzureDevOpsWorkItemUpdateRequest<'a> {
    pub org_url: Cow<'a, AzureDevOpsOrganizationUrl>,
    pub project: Option<AzureDevOpsProjectArgument<'a>>,
    pub auth_selection: AzureDevOpsAuthSelection,
    pub id: AzureDevOpsWorkItemId,
    pub patch: AzureDevOpsJsonPatch,
    /// Indicate whether to validate the changes without saving the work item.
    pub validate_only: bool,
    /// Do not fire notifications for this change.
    pub suppress_notifications: bool,
    pub if_rev: Option<i32>,
}

impl<'a> Arbitrary<'a> for AzureDevOpsWorkItemUpdateRequest<'static> {
    fn arbitrary(u: &mut arbitrary::Unstructured<'a>) -> arbitrary::Result<Self> {
        Ok(Self {
            org_url: Cow::Owned(AzureDevOpsOrganizationUrl::arbitrary(u)?),
            project: Some(AzureDevOpsProjectArgument::arbitrary(u)?.into_owned()),
            auth_selection: AzureDevOpsAuthSelection::arbitrary(u)?,
            id: AzureDevOpsWorkItemId::arbitrary(u)?,
            patch: AzureDevOpsJsonPatch::arbitrary(u)?,
            validate_only: bool::arbitrary(u)?,
            suppress_notifications: bool::arbitrary(u)?,
            if_rev: Option::<i32>::arbitrary(u)?,
        })
    }
}

impl HasCacheKey for AzureDevOpsWorkItemUpdateRequest<'_> {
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
        let mut key =
            CacheKey::from_relative_path(path.join("work-item/update").join(self.id.to_string()))?;
        key.valid_for = Duration::ZERO;
        Ok(key)
    }
}

impl InvalidatesOwnCacheKey for AzureDevOpsWorkItemUpdateRequest<'_> {}

impl Operation for AzureDevOpsWorkItemUpdateRequest<'_> {
    type Subspace = SingleActionSubspace;
    type Error = eyre::Report;
    type Output = AzureDevOpsWorkItem;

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
        ActionSubspaceSpec::new(
            &[Effect::Write],
            [
                action_subspace_ref::<AzureDevOpsProjectsListRequest<'static>>(
                    SingleActionSubspace::Default,
                ),
            ],
        )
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
            let cache_key = self.cache_key()?;
            let mut patch = self.patch;
            if let Some(revision) = self.if_rev {
                ensure!(revision > 0, "Revision must be positive");
                patch.insert(
                    0,
                    AzureDevOpsJsonPatchOperation::Test {
                        path: "/rev".to_owned(),
                        value: ArbitraryJson::try_from_facet(&revision)?,
                    },
                );
            }
            let mut url =
                AzureDevOpsWorkItemUrl::new(Cow::Borrowed(self.org_url.as_ref()), self.id)
                    .into_url_with_project(self.project.clone())?;
            url.query_pairs_mut()
                .append_pair(
                    "validateOnly",
                    if self.validate_only { "true" } else { "false" },
                )
                .append_pair(
                    "suppressNotifications",
                    if self.suppress_notifications {
                        "true"
                    } else {
                        "false"
                    },
                )
                .append_pair("$expand", "all");
            let request = RestRequest::from_method_and_url(Method::PATCH, url)?
                .headers(RequestHeaders::from_header(
                    "Content-Type",
                    "application/json-patch+json",
                )?)
                .body(facet_json::to_string(&patch)?)
                .cache(cache_key)
                .authentication(self.auth_selection.into());
            executor
                .deferred(
                    "updating a work item and invalidating its cached reads",
                    |executor| async move {
                    let response = request.receive::<AzureDevOpsWorkItem>(&executor).await;
                    if !self.validate_only {
                        // A transport or decoding failure can still follow a committed PATCH.
                        let item_invalidation = AzureDevOpsWorkItemGetRequest {
                            org_url: Cow::Borrowed(self.org_url.as_ref()),
                            project: None,
                            auth_selection: self.auth_selection,
                            id: self.id,
                            expand: AzureDevOpsWorkItemExpand::All,
                            fields: Vec::new(),
                            as_of: None,
                        }
                        .execute(&executor)
                        .invalidate()
                        .await;
                        let project = self.project.or_else(|| {
                            response
                                .as_ref()
                                .ok()?
                                .fields
                                .team_project
                                .as_ref()
                                .map(AzureDevOpsProjectArgument::from)
                        });
                        let project_invalidation = async {
                            let Some(project) = project else {
                                return eyre::Ok(());
                            };
                            let project_id = match project {
                                AzureDevOpsProjectArgument::Id(project_id) => *project_id.as_ref(),
                                AzureDevOpsProjectArgument::Name(_) => {
                                    let projects = AzureDevOpsProjectsListRequest {
                                        org_url: Cow::Borrowed(self.org_url.as_ref()),
                                        auth_selection: self.auth_selection,
                                    }
                                    .execute(&executor)
                                    .await?;
                                    let Some(entry) = projects.iter().find(|entry| project.matches(entry)) else {
                                        eyre::bail!("Azure DevOps project {project} was not found during work item cache invalidation");
                                    };
                                    entry.id
                                }
                            };
                            AzureDevOpsProjectWorkItemListRequest {
                                org_url: Cow::Borrowed(self.org_url.as_ref()),
                                auth_selection: self.auth_selection,
                                project_id,
                                limit: AzureDevOpsProjectWorkItemListRequest::DEFAULT_LIMIT,
                            }
                            .execute(&executor)
                            .invalidate()
                            .await
                        }
                        .await;
                        if let Err(error) = item_invalidation.and(project_invalidation) {
                            match response {
                                Ok(_) => warn!(
                                    work_item = %self.id,
                                    error = ?error,
                                    "Saved work item but failed to invalidate cached reads"
                                ),
                                Err(response_error) => {
                                    return Err(response_error.wrap_err(format!(
                                        "work item cache invalidation also failed: {error:#}"
                                    )));
                                }
                            }
                        }
                    }
                    let item = response?;
                    ensure!(
                        item.id == self.id,
                        "Work item update returned a different item ID"
                    );
                    Ok(item)
                    },
                )
                .await
        })
    }
}

cloud_terrastodon_registry::register_thing!(AzureDevOpsWorkItemUpdateRequest<'static>);
cloud_terrastodon_registry::register_arbitrary!(AzureDevOpsWorkItemUpdateRequest<'static>);
cloud_terrastodon_registry::register_operation!(AzureDevOpsWorkItemUpdateRequest<'static>);
