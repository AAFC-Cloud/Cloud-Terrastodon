use crate::app::MyApp;
use crate::azure_devops_project_data::AzureDevOpsProjectData;
use crate::portal_azure_content::PortalAzureContent;
use crate::portal_azure_devops_project_view::PortalAzureDevOpsProjectView;
use crate::portal_tab_id::PortalTabId;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops::AzureDevOpsProjectId;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemExpand;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemGetRequest;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemId;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemTypeFormGetRequest;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemUpdateRequest;
use cloud_terrastodon_command::app_work::Loadable;
use cloud_terrastodon_command::app_work::LoadableWorkBuilder;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use std::borrow::Cow;
use std::fmt::Debug;
use std::sync::Arc;
use std::time::Instant;

impl MyApp {
    pub(crate) fn azure_devops_work_item_title_in<'a>(
        &self,
        content: &'a PortalAzureContent,
        organization: &AzureDevOpsOrganizationUrl,
        project: AzureDevOpsProjectId,
        id: AzureDevOpsWorkItemId,
    ) -> Option<&'a str> {
        let auth = self.ready_azure_devops_authentication_in(content, organization)?;
        let item = content
            .azure_devops_work_items
            .get(organization, project, id, auth)
            .and_then(|editor| editor.item.as_loaded());
        if let Some(title) = item.and_then(|item| item.fields.title.as_deref()) {
            return Some(title);
        }
        let AzureDevOpsProjectData::WorkItems(items) = content
            .azure_devops_projects
            .section(
                organization,
                auth,
                project,
                PortalAzureDevOpsProjectView::WorkItems,
            )
            .as_loaded()?
        else {
            return None;
        };
        items
            .iter()
            .find(|row| row.item.id == id)?
            .item
            .fields
            .title
            .as_deref()
    }

    pub(crate) fn has_unsaved_azure_devops_work_item_in(
        &self,
        content: &PortalAzureContent,
        organization: &AzureDevOpsOrganizationUrl,
        project: AzureDevOpsProjectId,
        id: AzureDevOpsWorkItemId,
    ) -> bool {
        content
            .azure_devops_work_items
            .has_dirty_editor(organization, project, id)
    }

    pub(crate) fn is_saving_azure_devops_work_item_in(
        &self,
        content: &PortalAzureContent,
        organization: &AzureDevOpsOrganizationUrl,
        project: AzureDevOpsProjectId,
        id: AzureDevOpsWorkItemId,
    ) -> bool {
        content
            .azure_devops_work_items
            .has_pending_save(organization, project, id)
    }

    pub(crate) fn discard_azure_devops_work_item_edits(
        &mut self,
        tab: PortalTabId,
        organization: &AzureDevOpsOrganizationUrl,
        project: AzureDevOpsProjectId,
        id: AzureDevOpsWorkItemId,
    ) {
        if let Some(content) = self.azure_content_for_tab_mut(tab) {
            content
                .azure_devops_work_items
                .discard(organization, project, id);
        }
    }

    pub(crate) fn can_refresh_azure_devops_work_item_in(
        &self,
        content: &PortalAzureContent,
        organization: &AzureDevOpsOrganizationUrl,
        project: AzureDevOpsProjectId,
        id: AzureDevOpsWorkItemId,
    ) -> bool {
        self.ready_azure_devops_authentication_in(content, organization)
            .is_some_and(|auth| {
                !self.is_saving_azure_devops_work_item_in(content, organization, project, id)
                    && content
                        .azure_devops_work_items
                        .get(organization, project, id, auth)
                        .is_none_or(|editor| !editor.is_loading())
            })
    }

    pub(crate) fn load_azure_devops_work_item(
        &mut self,
        organization: &AzureDevOpsOrganizationUrl,
        project: AzureDevOpsProjectId,
        id: AzureDevOpsWorkItemId,
        refresh: bool,
    ) {
        let Some(auth) = self.ready_azure_devops_authentication_for(organization) else {
            return;
        };
        if let Some(editor) =
            self.azure
                .azure_devops_work_items
                .get(organization, project, id, auth)
            && (!refresh || editor.is_loading() || editor.is_dirty())
        {
            return;
        }
        let generation = self.azure.account_generation;
        let scoped_organization = organization.clone();
        let request = AzureDevOpsWorkItemGetRequest {
            org_url: Cow::Owned(organization.clone()),
            project: Some(project.into()),
            auth_selection: auth,
            id,
            expand: AzureDevOpsWorkItemExpand::All,
            fields: Vec::new(),
            as_of: None,
        };
        self.enqueue_work_item_request(
            format!("Load work item {id}"),
            move |app, response| {
                if let Some(content) = app.azure_content_mut(generation) {
                    content
                        .azure_devops_work_items
                        .insert_editor(scoped_organization.clone(), project, id, auth)
                        .publish_read(response);
                }
            },
            async move |executor| {
                request
                    .execute(&executor)
                    .with_invalidation(refresh)
                    .await
                    .map(Arc::new)
            },
        );
    }

    pub(crate) fn load_azure_devops_work_item_form(
        &mut self,
        organization: &AzureDevOpsOrganizationUrl,
        project: AzureDevOpsProjectId,
        id: AzureDevOpsWorkItemId,
        refresh: bool,
    ) {
        let Some(auth) = self.ready_azure_devops_authentication_for(organization) else {
            return;
        };
        let Some(editor) = self
            .azure
            .azure_devops_work_items
            .get(organization, project, id, auth)
        else {
            return;
        };
        if !matches!(editor.form, Loadable::NotLoaded)
            && (!refresh || matches!(editor.form, Loadable::Loading { .. }))
        {
            return;
        }
        let Some(name) = editor
            .item
            .as_loaded()
            .and_then(|item| item.fields.work_item_type.clone())
        else {
            return;
        };
        let generation = self.azure.account_generation;
        let scoped_organization = organization.clone();
        let request = AzureDevOpsWorkItemTypeFormGetRequest {
            org_url: Cow::Owned(organization.clone()),
            project: project.into(),
            auth_selection: auth,
            name: name.clone(),
        };
        self.enqueue_work_item_request(
            format!("Load work item {id} form"),
            move |app, response| {
                if let Some(content) = app.azure_content_mut(generation)
                    && let Some(editor) = content.azure_devops_work_items.get_mut(
                        &scoped_organization,
                        project,
                        id,
                        auth,
                    )
                    && editor
                        .item
                        .as_loaded()
                        .and_then(|item| item.fields.work_item_type.as_ref())
                        == Some(&name)
                {
                    editor.form = response;
                }
            },
            async move |executor| {
                request
                    .execute(&executor)
                    .with_invalidation(refresh)
                    .await
                    .map(Arc::new)
            },
        );
    }

    pub(crate) fn save_azure_devops_work_item(
        &mut self,
        organization: &AzureDevOpsOrganizationUrl,
        project: AzureDevOpsProjectId,
        id: AzureDevOpsWorkItemId,
    ) -> eyre::Result<()> {
        let Some(auth) = self.ready_azure_devops_authentication_for(organization) else {
            return Ok(());
        };
        let Some(editor) = self
            .azure
            .azure_devops_work_items
            .get(organization, project, id, auth)
        else {
            return Ok(());
        };
        let Some((item, draft)) = editor.item.as_loaded().zip(editor.draft.as_ref()) else {
            return Ok(());
        };
        if editor.is_saving() || !draft.has_changes(item) || draft.validation_error(item).is_some()
        {
            return Ok(());
        }
        let tab = self.tabs.active_id();
        let scoped_organization = organization.clone();
        let request = AzureDevOpsWorkItemUpdateRequest {
            org_url: Cow::Owned(organization.clone()),
            project: Some(project.into()),
            auth_selection: auth,
            id,
            patch: draft.edits(item).into_patch()?,
            validate_only: false,
            suppress_notifications: false,
            if_rev: Some(item.rev),
        };
        self.enqueue_work_item_request(
            format!("Save work item {id}"),
            move |app, response| {
                if let Some(saved) = response.as_loaded() {
                    for content in app.open_azure_contents_mut() {
                        content.azure_devops_projects.reconcile_work_item_update(
                            &scoped_organization,
                            auth,
                            project,
                            saved,
                        );
                        if let Some(editor) = content.azure_devops_work_items.get_mut(
                            &scoped_organization,
                            project,
                            id,
                            auth,
                        ) && !editor.is_dirty()
                            && !editor.is_loading()
                            && editor
                                .item
                                .as_loaded()
                                .is_some_and(|item| item.rev < saved.rev)
                        {
                            let now = Instant::now();
                            editor.publish_read(Loadable::Loaded {
                                value: Arc::clone(saved),
                                started_at: now,
                                finished_at: now,
                            });
                        }
                    }
                }
                if let Some(content) = app.azure_content_for_tab_mut(tab)
                    && let Some(editor) = content.azure_devops_work_items.get_mut(
                        &scoped_organization,
                        project,
                        id,
                        auth,
                    )
                {
                    editor.publish_save(response);
                }
            },
            async move |executor| request.execute(&executor).await.map(Arc::new),
        );
        Ok(())
    }

    pub(crate) fn enqueue_work_item_request<F, Fut, T>(
        &mut self,
        description: String,
        publish: impl Fn(&mut MyApp, Loadable<Arc<T>>) + Clone + Send + Sync + 'static,
        work: F,
    ) where
        F: FnOnce(CloudTerrastodonExecutor) -> Fut + Send + 'static,
        Fut: Future<Output = eyre::Result<Arc<T>>> + Send + 'static,
        T: Debug + Send + Sync + 'static,
    {
        let executor = self.executor.clone();
        let work_cache = self.work_cache.clone();
        let cancellation = executor.cancellation().clone();
        let started_at = Instant::now();
        let queued = LoadableWorkBuilder::<MyApp, _>::new()
            .description(description)
            .setter(publish.clone())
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
            publish(
                self,
                Loadable::Failed {
                    error: error.into(),
                    started_at,
                    finished_at: Instant::now(),
                },
            );
        }
    }
}
