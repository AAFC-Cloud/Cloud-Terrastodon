use crate::app::MyApp;
use crate::azure_devops_pipeline_data::AzureDevOpsPipelineData;
use crate::azure_devops_pipeline_run_inventory::AzureDevOpsPipelineRunInventory;
use crate::azure_devops_project_data::AzureDevOpsProjectData;
use crate::portal_azure_content::PortalAzureContent;
use crate::portal_azure_devops_pipeline_run_target::PortalAzureDevOpsPipelineRunTarget;
use crate::portal_azure_devops_pipeline_view::PortalAzureDevOpsPipelineView;
use crate::portal_azure_devops_project_view::PortalAzureDevOpsProjectView;
use cloud_terrastodon_auth_types::AzureDevOpsAuthSelection;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildDefinition;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildDefinitionId;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildId;
use cloud_terrastodon_azure_devops::AzureDevOpsGitBranchListRequest;
use cloud_terrastodon_azure_devops::AzureDevOpsGitBranchName;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops::AzureDevOpsProjectId;
use cloud_terrastodon_azure_devops::AzureDevOpsRepoId;
use cloud_terrastodon_command::app_work::Loadable;
use cloud_terrastodon_command::app_work::LoadableWorkBuilder;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt::Debug;
use std::sync::Arc;
use std::time::Instant;

type PipelineSections = HashMap<
    (
        AzureDevOpsAuthSelection,
        AzureDevOpsProjectId,
        AzureDevOpsBuildDefinitionId,
        PortalAzureDevOpsPipelineView,
    ),
    Loadable<AzureDevOpsPipelineData>,
>;
type RepositoryBranches =
    HashMap<(AzureDevOpsAuthSelection, AzureDevOpsRepoId), Loadable<Vec<AzureDevOpsGitBranchName>>>;
type PipelineRuns = HashMap<
    (
        AzureDevOpsAuthSelection,
        AzureDevOpsProjectId,
        AzureDevOpsBuildId,
    ),
    AzureDevOpsPipelineRunInventory,
>;

/// Pipeline responses and Git branches retained for the selected organization and credential.
#[derive(Default)]
pub(crate) struct AzureDevOpsPipelineInventory {
    sections: HashMap<AzureDevOpsOrganizationUrl, PipelineSections>,
    branches: HashMap<AzureDevOpsOrganizationUrl, RepositoryBranches>,
    runs: HashMap<AzureDevOpsOrganizationUrl, PipelineRuns>,
}

impl AzureDevOpsPipelineInventory {
    pub fn run(
        &self,
        target: &PortalAzureDevOpsPipelineRunTarget,
        authentication: AzureDevOpsAuthSelection,
    ) -> Option<&AzureDevOpsPipelineRunInventory> {
        self.runs
            .get(&target.organization)?
            .get(&(authentication, target.project, target.build_id))
    }

    pub fn run_mut(
        &mut self,
        target: &PortalAzureDevOpsPipelineRunTarget,
        authentication: AzureDevOpsAuthSelection,
    ) -> &mut AzureDevOpsPipelineRunInventory {
        self.runs
            .entry(target.organization.clone())
            .or_default()
            .entry((authentication, target.project, target.build_id))
            .or_default()
    }

    pub fn section(
        &self,
        organization: &AzureDevOpsOrganizationUrl,
        authentication: AzureDevOpsAuthSelection,
        project: AzureDevOpsProjectId,
        definition_id: AzureDevOpsBuildDefinitionId,
        view: &PortalAzureDevOpsPipelineView,
    ) -> &Loadable<AzureDevOpsPipelineData> {
        self.sections
            .get(organization)
            .and_then(|sections| {
                sections.get(&(
                    authentication,
                    project,
                    definition_id,
                    view.data_view().clone(),
                ))
            })
            .unwrap_or(&Loadable::NotLoaded)
    }

    pub fn definition(
        &self,
        organization: &AzureDevOpsOrganizationUrl,
        authentication: AzureDevOpsAuthSelection,
        project: AzureDevOpsProjectId,
        definition_id: AzureDevOpsBuildDefinitionId,
    ) -> Option<&Arc<AzureDevOpsBuildDefinition>> {
        let AzureDevOpsPipelineData::Definition(definition) = self
            .section(
                organization,
                authentication,
                project,
                definition_id,
                &PortalAzureDevOpsPipelineView::Settings,
            )
            .as_loaded()?
        else {
            return None;
        };
        Some(definition)
    }

    pub fn branches(
        &self,
        organization: &AzureDevOpsOrganizationUrl,
        authentication: AzureDevOpsAuthSelection,
        repository: AzureDevOpsRepoId,
    ) -> &Loadable<Vec<AzureDevOpsGitBranchName>> {
        self.branches
            .get(organization)
            .and_then(|repositories| repositories.get(&(authentication, repository)))
            .unwrap_or(&Loadable::NotLoaded)
    }

    pub fn is_loading(&self) -> bool {
        self.sections
            .values()
            .flat_map(HashMap::values)
            .any(is_loading)
            || self
                .branches
                .values()
                .flat_map(HashMap::values)
                .any(is_loading)
            || self
                .runs
                .values()
                .flat_map(HashMap::values)
                .any(AzureDevOpsPipelineRunInventory::is_loading)
    }
}

impl MyApp {
    pub(crate) fn azure_devops_pipeline_name_in<'a>(
        &self,
        content: &'a PortalAzureContent,
        organization: &AzureDevOpsOrganizationUrl,
        project: AzureDevOpsProjectId,
        definition_id: AzureDevOpsBuildDefinitionId,
    ) -> Option<&'a str> {
        let authentication = self.ready_azure_devops_authentication_in(content, organization)?;
        if let Some(definition) = content.azure_devops_pipelines.definition(
            organization,
            authentication,
            project,
            definition_id,
        ) {
            return Some(definition.name.as_str());
        }
        let AzureDevOpsProjectData::Pipelines(pipelines) = content
            .azure_devops_projects
            .section(
                organization,
                authentication,
                project,
                PortalAzureDevOpsProjectView::Pipelines,
            )
            .as_loaded()?
        else {
            return None;
        };
        pipelines
            .iter()
            .find(|row| row.definition.id == definition_id)
            .map(|row| row.definition.name.as_str())
    }

    pub(crate) fn can_refresh_azure_devops_pipeline_in(
        &self,
        content: &PortalAzureContent,
        organization: &AzureDevOpsOrganizationUrl,
        project: AzureDevOpsProjectId,
        definition_id: AzureDevOpsBuildDefinitionId,
        view: &PortalAzureDevOpsPipelineView,
    ) -> bool {
        self.ready_azure_devops_authentication_in(content, organization)
            .is_some_and(|authentication| {
                !is_loading(content.azure_devops_pipelines.section(
                    organization,
                    authentication,
                    project,
                    definition_id,
                    view,
                ))
            })
    }

    pub(crate) fn load_azure_devops_pipeline(
        &mut self,
        organization: &AzureDevOpsOrganizationUrl,
        project: AzureDevOpsProjectId,
        definition_id: AzureDevOpsBuildDefinitionId,
        view: &PortalAzureDevOpsPipelineView,
        refresh: bool,
    ) {
        let Some(authentication) = self.ready_azure_devops_authentication_for(organization) else {
            return;
        };
        let response = self.azure.azure_devops_pipelines.section(
            organization,
            authentication,
            project,
            definition_id,
            view,
        );
        if !should_load(response, refresh) {
            return;
        }
        if refresh
            && *view == PortalAzureDevOpsPipelineView::Variables
            && let Some(definition) = self
                .azure
                .azure_devops_pipelines
                .definition(organization, authentication, project, definition_id)
                .cloned()
        {
            self.refresh_azure_devops_pipeline_variable_objects(
                organization,
                project,
                authentication,
                &definition,
            );
        }
        if refresh
            && matches!(view, PortalAzureDevOpsPipelineView::Yaml(_))
            && let Some(repo_id) = self
                .azure
                .azure_devops_pipelines
                .definition(organization, authentication, project, definition_id)
                .and_then(|definition| definition.repository.azure_repos_id().ok())
        {
            self.load_azure_devops_pipeline_branches(organization, authentication, repo_id, true);
        }
        let view = view.data_view().clone();
        let description = format!(
            "Load pipeline {definition_id} {}",
            view.label().to_lowercase()
        );
        let work_organization = organization.clone();
        let response_organization = organization.clone();
        let response_view = view.clone();
        self.queue_pipeline_work(
            description,
            move |inventory, response| {
                inventory
                    .sections
                    .entry(response_organization.clone())
                    .or_default()
                    .insert(
                        (
                            authentication,
                            project,
                            definition_id,
                            response_view.clone(),
                        ),
                        response,
                    );
            },
            async move |executor| {
                AzureDevOpsPipelineData::load(
                    view,
                    &work_organization,
                    project,
                    definition_id,
                    authentication,
                    refresh,
                    &executor,
                )
                .await
            },
        );
    }

    pub(crate) fn load_azure_devops_pipeline_branches(
        &mut self,
        organization: &AzureDevOpsOrganizationUrl,
        authentication: AzureDevOpsAuthSelection,
        repo_id: AzureDevOpsRepoId,
        refresh: bool,
    ) {
        if !should_load(
            self.azure
                .azure_devops_pipelines
                .branches(organization, authentication, repo_id),
            refresh,
        ) {
            return;
        }
        let work_organization = organization.clone();
        let response_organization = organization.clone();
        self.queue_pipeline_work(
            "Load pipeline repository branches".to_owned(),
            move |inventory, response| {
                inventory
                    .branches
                    .entry(response_organization.clone())
                    .or_default()
                    .insert((authentication, repo_id), response);
            },
            async move |executor| {
                AzureDevOpsGitBranchListRequest {
                    org_url: Cow::Borrowed(&work_organization),
                    repo_id,
                    auth_selection: authentication,
                }
                .execute(&executor)
                .with_invalidation(refresh)
                .await
            },
        );
    }

    pub(crate) fn queue_pipeline_work<T, F, Fut>(
        &mut self,
        description: String,
        setter: impl Fn(&mut AzureDevOpsPipelineInventory, Loadable<T>) + Clone + Send + Sync + 'static,
        work: F,
    ) where
        T: Debug + Send + 'static,
        F: FnOnce(CloudTerrastodonExecutor) -> Fut + Send + 'static,
        Fut: Future<Output = eyre::Result<T>> + Send + 'static,
    {
        let generation = self.azure.account_generation;
        let executor = self.executor.clone();
        let cancellation = executor.cancellation().clone();
        let work_cache = self.work_cache.clone();
        let started_at = Instant::now();
        let publish = setter.clone();
        let queued = LoadableWorkBuilder::<MyApp, T>::new()
            .description(description)
            .setter(move |app, response| {
                if let Some(content) = app.azure_content_mut(generation) {
                    publish(&mut content.azure_devops_pipelines, response);
                }
            })
            .work(async move |scope| {
                let executor = work_cache.job_executor(&executor.with_cancellation_scope(scope))?;
                work(executor).await
            })
            .build()
            .enqueue(
                &self.work_tracker.clone(),
                self.tx.clone(),
                self,
                &cancellation,
            );
        if let Err(error) = queued {
            setter(
                &mut self.azure.azure_devops_pipelines,
                Loadable::Failed {
                    error: error.into(),
                    started_at,
                    finished_at: Instant::now(),
                },
            );
        }
    }
}

pub(crate) fn is_loading<T>(response: &Loadable<T>) -> bool {
    matches!(response, Loadable::Loading { .. })
}

pub(crate) fn should_load<T>(response: &Loadable<T>, refresh: bool) -> bool {
    matches!(response, Loadable::NotLoaded) || (refresh && !is_loading(response))
}
