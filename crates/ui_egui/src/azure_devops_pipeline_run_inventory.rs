use crate::app::MyApp;
use crate::azure_devops_pipeline_data::AzureDevOpsPipelineData;
use crate::azure_devops_pipeline_inventory::is_loading;
use crate::azure_devops_pipeline_inventory::should_load;
use crate::azure_devops_pipeline_log_view::AzureDevOpsPipelineLogView;
use crate::azure_devops_pipeline_timeline::AzureDevOpsPipelineTimeline;
use crate::portal_azure_content::PortalAzureContent;
use crate::portal_azure_devops_pipeline_run_target::PortalAzureDevOpsPipelineRunTarget;
use crate::portal_azure_devops_pipeline_view::PortalAzureDevOpsPipelineView;
use cloud_terrastodon_azure_devops::AzureDevOpsBuild;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildGetRequest;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildLogGetRequest;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildLogId;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildTimelineGetRequest;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildTimelineId;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildTimelineRecord;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildTimelineRecordId;
use cloud_terrastodon_command::app_work::Loadable;
use cloud_terrastodon_execution::ExecutableRequest;
use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::Arc;

pub(crate) type PipelineRecordSelection = (
    Option<AzureDevOpsBuildTimelineId>,
    AzureDevOpsBuildTimelineRecordId,
);

/// Tab-local state for inspecting one run under a selected credential.
#[derive(Default)]
pub(crate) struct AzureDevOpsPipelineRunInventory {
    pub build: Loadable<Arc<AzureDevOpsBuild>>,
    timelines: HashMap<Option<AzureDevOpsBuildTimelineId>, Loadable<AzureDevOpsPipelineTimeline>>,
    logs: HashMap<AzureDevOpsBuildLogId, Loadable<AzureDevOpsPipelineLogView>>,
    pub selected: Option<PipelineRecordSelection>,
}

impl AzureDevOpsPipelineRunInventory {
    pub fn is_loading(&self) -> bool {
        is_loading(&self.build)
            || self.timelines.values().any(is_loading)
            || self.logs.values().any(is_loading)
    }

    pub fn timeline(
        &self,
        id: Option<AzureDevOpsBuildTimelineId>,
    ) -> &Loadable<AzureDevOpsPipelineTimeline> {
        self.timelines.get(&id).unwrap_or(&Loadable::NotLoaded)
    }

    pub fn log(&self, id: AzureDevOpsBuildLogId) -> &Loadable<AzureDevOpsPipelineLogView> {
        self.logs.get(&id).unwrap_or(&Loadable::NotLoaded)
    }

    pub fn selected_record(&self) -> Option<&AzureDevOpsBuildTimelineRecord> {
        let (timeline, id) = self.selected?;
        self.timeline(timeline).as_loaded()?.record(id)
    }
}

impl MyApp {
    pub(crate) fn pipeline_run_build<'a>(
        &self,
        content: &'a PortalAzureContent,
        target: &PortalAzureDevOpsPipelineRunTarget,
    ) -> Option<&'a AzureDevOpsBuild> {
        let auth = self.ready_azure_devops_authentication_in(content, &target.organization)?;
        let inventory = &content.azure_devops_pipelines;
        if let Some(build) = inventory
            .run(target, auth)
            .and_then(|run| run.build.as_loaded())
        {
            return Some(build.as_ref());
        }
        let AzureDevOpsPipelineData::Runs(rows) = inventory
            .section(
                &target.organization,
                auth,
                target.project,
                target.definition_id,
                &PortalAzureDevOpsPipelineView::RunHistory,
            )
            .as_loaded()?
        else {
            return None;
        };
        rows.iter()
            .find(|row| row.build.id == target.build_id)
            .map(|row| row.build.as_ref())
    }

    pub(crate) fn can_refresh_pipeline_run(
        &self,
        content: &PortalAzureContent,
        target: &PortalAzureDevOpsPipelineRunTarget,
    ) -> bool {
        self.ready_azure_devops_authentication_in(content, &target.organization)
            .is_some_and(|auth| {
                content
                    .azure_devops_pipelines
                    .run(target, auth)
                    .is_none_or(|run| !run.is_loading())
            })
    }

    pub(crate) fn load_pipeline_run(
        &mut self,
        target: &PortalAzureDevOpsPipelineRunTarget,
        refresh: bool,
    ) {
        let Some(auth) = self.ready_azure_devops_authentication_for(&target.organization) else {
            return;
        };
        let inventory = self.azure.azure_devops_pipelines.run(target, auth);
        let selected_timeline =
            inventory.and_then(|run| run.selected.and_then(|(timeline, _)| timeline));
        let selected_log =
            inventory.and_then(|run| run.selected_record()?.log.as_ref().map(|log| log.id));
        if inventory.is_none_or(|run| should_load(&run.build, refresh)) {
            let response_target = target.clone();
            let request = AzureDevOpsBuildGetRequest {
                org_url: Cow::Owned(target.organization.clone()),
                project: target.project.into(),
                auth_selection: auth,
                build_id: target.build_id,
            };
            self.queue_pipeline_work(
                format!("Load pipeline run {}", target.build_id),
                move |inventory, response| {
                    inventory.run_mut(&response_target, auth).build = response
                },
                async move |executor| request.execute(&executor).with_invalidation(refresh).await,
            );
        }
        self.load_pipeline_timeline(target, None, refresh);
        if refresh {
            if let Some(timeline) = selected_timeline {
                self.load_pipeline_timeline(target, Some(timeline), true);
            }
            if let Some(log) = selected_log {
                self.load_pipeline_log(target, log, true);
            }
        }
    }

    pub(crate) fn load_pipeline_timeline(
        &mut self,
        target: &PortalAzureDevOpsPipelineRunTarget,
        id: Option<AzureDevOpsBuildTimelineId>,
        refresh: bool,
    ) {
        let Some(auth) = self.ready_azure_devops_authentication_for(&target.organization) else {
            return;
        };
        if self
            .azure
            .azure_devops_pipelines
            .run(target, auth)
            .is_some_and(|run| !should_load(run.timeline(id), refresh))
        {
            return;
        }
        let response_target = target.clone();
        let request = AzureDevOpsBuildTimelineGetRequest {
            org_url: Cow::Owned(target.organization.clone()),
            project: target.project.into(),
            auth_selection: auth,
            build_id: target.build_id,
            timeline_id: id,
        };
        self.queue_pipeline_work(
            format!("Load timeline for run {}", target.build_id),
            move |inventory, response| {
                inventory
                    .run_mut(&response_target, auth)
                    .timelines
                    .insert(id, response);
            },
            async move |executor| {
                request
                    .execute(&executor)
                    .with_invalidation(refresh)
                    .await
                    .map(AzureDevOpsPipelineTimeline::new)
            },
        );
    }

    pub(crate) fn load_pipeline_log(
        &mut self,
        target: &PortalAzureDevOpsPipelineRunTarget,
        id: AzureDevOpsBuildLogId,
        refresh: bool,
    ) {
        let Some(auth) = self.ready_azure_devops_authentication_for(&target.organization) else {
            return;
        };
        if self
            .azure
            .azure_devops_pipelines
            .run(target, auth)
            .is_some_and(|run| !should_load(run.log(id), refresh))
        {
            return;
        }
        let response_target = target.clone();
        let request = AzureDevOpsBuildLogGetRequest {
            org_url: Cow::Owned(target.organization.clone()),
            project: target.project.into(),
            auth_selection: auth,
            build_id: target.build_id,
            log_id: id,
        };
        self.queue_pipeline_work(
            format!("Load log {id} for run {}", target.build_id),
            move |inventory, response| {
                inventory
                    .run_mut(&response_target, auth)
                    .logs
                    .insert(id, response);
            },
            async move |executor| {
                request
                    .execute(&executor)
                    .with_invalidation(refresh)
                    .await
                    .map(AzureDevOpsPipelineLogView::new)
            },
        );
    }
}
