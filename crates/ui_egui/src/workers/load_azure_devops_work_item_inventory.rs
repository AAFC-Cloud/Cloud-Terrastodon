use crate::app::MyApp;
use crate::azure_devops_project_inventory::ProjectKey;
use crate::azure_devops_work_item_row::AzureDevOpsWorkItemRow;
use crate::azure_devops_work_item_scope::AzureDevOpsWorkItemScope;
use cloud_terrastodon_azure_devops::AzureDevOpsBacklogLevelListRequest;
use cloud_terrastodon_azure_devops::AzureDevOpsBacklogWorkItemListRequest;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemAncestorListRequest;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemId;
use cloud_terrastodon_command::app_work::Loadable;
use cloud_terrastodon_execution::ExecutableRequest;
use std::borrow::Cow;
use std::sync::Arc;

impl MyApp {
    pub(crate) fn load_azure_devops_work_item_scope(
        &mut self,
        key: &ProjectKey,
        scope: &AzureDevOpsWorkItemScope,
        refresh: bool,
    ) {
        let generation = self.azure.account_generation;
        let (organization, authentication, project) = key;
        let scope_key = (key.clone(), scope.clone());
        match scope {
            AzureDevOpsWorkItemScope::Recent => {}
            AzureDevOpsWorkItemScope::Team(team) => {
                if matches!(
                    self.azure
                        .azure_devops_projects
                        .backlog_levels
                        .get(&scope_key),
                    Some(Loadable::Loading { .. })
                ) {
                    return;
                }
                let request = AzureDevOpsBacklogLevelListRequest {
                    org_url: Cow::Owned(organization.clone()),
                    project: (*project).into(),
                    auth_selection: *authentication,
                    team: *team,
                };
                self.enqueue_work_item_request(
                    "Load Azure DevOps backlog levels".to_owned(),
                    move |app, result| {
                        if let Some(content) = app.azure_content_mut(generation) {
                            content
                                .azure_devops_projects
                                .backlog_levels
                                .insert(scope_key.clone(), result);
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
            AzureDevOpsWorkItemScope::Backlog(team, backlog) => {
                if matches!(
                    self.azure
                        .azure_devops_projects
                        .backlog_rows
                        .get(&scope_key),
                    Some(Loadable::Loading { .. })
                ) {
                    return;
                }
                let request = AzureDevOpsBacklogWorkItemListRequest {
                    org_url: Cow::Owned(organization.clone()),
                    project: (*project).into(),
                    auth_selection: *authentication,
                    team: *team,
                    backlog: backlog.clone(),
                };
                let organization = organization.clone();
                let project = *project;
                self.enqueue_work_item_request(
                    format!("Load Azure DevOps backlog {backlog}"),
                    move |app, result| {
                        if let Some(content) = app.azure_content_mut(generation) {
                            content
                                .azure_devops_projects
                                .backlog_rows
                                .insert(scope_key.clone(), result);
                        }
                    },
                    async move |executor| {
                        let items = request
                            .execute(&executor)
                            .with_invalidation(refresh)
                            .await?;
                        Ok(Arc::new(
                            items
                                .into_iter()
                                .map(|item| {
                                    AzureDevOpsWorkItemRow::new(&organization, project, item)
                                })
                                .collect(),
                        ))
                    },
                );
            }
        }
    }

    pub(crate) fn load_azure_devops_work_item_ancestors(
        &mut self,
        key: &ProjectKey,
        parents: Vec<AzureDevOpsWorkItemId>,
        refresh: bool,
    ) {
        let generation = self.azure.account_generation;
        let (organization, authentication, project) = key;
        let ancestor_key = (key.clone(), parents.clone());
        if matches!(
            self.azure
                .azure_devops_projects
                .ancestor_rows
                .get(&ancestor_key),
            Some(Loadable::Loading { .. })
        ) {
            return;
        }
        let request = AzureDevOpsWorkItemAncestorListRequest {
            org_url: Cow::Owned(organization.clone()),
            project: (*project).into(),
            auth_selection: *authentication,
            parent_ids: parents,
        };
        let organization = organization.clone();
        let project = *project;
        self.enqueue_work_item_request(
            "Load Azure DevOps work item parents".to_owned(),
            move |app, result| {
                if let Some(content) = app.azure_content_mut(generation) {
                    content
                        .azure_devops_projects
                        .ancestor_rows
                        .insert(ancestor_key.clone(), result);
                }
            },
            async move |executor| {
                let items = request
                    .execute(&executor)
                    .with_invalidation(refresh)
                    .await?;
                Ok(Arc::new(
                    items
                        .into_iter()
                        .map(|item| AzureDevOpsWorkItemRow::new(&organization, project, item))
                        .collect(),
                ))
            },
        );
    }
}
