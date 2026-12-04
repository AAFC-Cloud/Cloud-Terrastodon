use crate::app::MyApp;
use crate::azure_devops_pipeline_variable_row::AzureDevOpsPipelineVariableRow;
use crate::portal_tab_open::PortalTabOpen;
use crate::reflected_table::ReflectedTable;
use crate::reflected_table_column::ReflectedTableColumn;
use cloud_terrastodon_auth_types::AuthSource;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_auth_types::AzureDevOpsAuthSelection;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountNamespace;
use cloud_terrastodon_azure::EntraDirectoryObjectsByIdsRequest;
use cloud_terrastodon_azure_devops::AzureDevOpsBuildDefinition;
use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
use cloud_terrastodon_azure_devops::AzureDevOpsProjectId;
use cloud_terrastodon_azure_devops_cli::build::definition::AzureDevOpsPipelineVariable;
use cloud_terrastodon_command::app_work::Loadable;
use cloud_terrastodon_execution::ExecutableRequest;
use eframe::egui::Id;
use eframe::egui::Ui;
use teamy_tracing::gui::DiagnosticReportView;

pub(crate) fn show_azure_devops_pipeline_variables(
    app: &mut MyApp,
    ui: &mut Ui,
    organization: &AzureDevOpsOrganizationUrl,
    project: AzureDevOpsProjectId,
    authentication: AzureDevOpsAuthSelection,
    definition: &AzureDevOpsBuildDefinition,
) {
    let graph_authentication =
        app.pipeline_variables_graph_authentication(organization, authentication);
    let id = MyApp::pipeline_variables_id(organization, project, definition, graph_authentication);
    app.load_azure_devops_pipeline_variable_objects(id, graph_authentication, definition, false);

    let objects = app.azure.pipeline_variable_objects.get(&id);
    match objects {
        Some(Loadable::Failed { error, .. }) => {
            ui.collapsing("Could not resolve Entra objects", |ui| {
                DiagnosticReportView::new(error).show(ui);
            });
        }
        _ => {}
    }
    let rows = AzureDevOpsPipelineVariable::list(definition, objects.and_then(Loadable::as_loaded))
        .into_iter()
        .map(AzureDevOpsPipelineVariableRow::from)
        .collect::<Vec<_>>();
    let columns = [
        ReflectedTableColumn::new("Name", "name").with_width(170.0),
        ReflectedTableColumn::new("Value", "value").with_width(280.0),
        ReflectedTableColumn::new("Resolved value", "rich_value")
            .with_width(210.0)
            .with_link("directory_target"),
        ReflectedTableColumn::new("Secret", "secret")
            .with_width(96.0)
            .groupable(),
        ReflectedTableColumn::new("Settable at queue time", "allow_override"),
    ];
    if let Some(open) = ReflectedTable::new(id, &columns)
        .with_search_hint("Search variables")
        .with_result_count()
        .show_explorable(
            ui,
            &rows,
            |row| id.with(&row.name),
            &mut app.azure.checkboxes,
        )
    {
        let tenant_id = graph_authentication.map(|auth| auth.tenant_id);
        let background = matches!(open, PortalTabOpen::Background(_));
        match open {
            PortalTabOpen::Current(target) | PortalTabOpen::Background(target) => {
                PortalTabOpen::AzureLink {
                    target,
                    background,
                    tenant_id,
                    subscription_search: None,
                }
                .apply(app);
            }
            open => {
                open.apply(app);
            }
        }
    }
}

impl MyApp {
    fn pipeline_variables_id(
        organization: &AzureDevOpsOrganizationUrl,
        project: AzureDevOpsProjectId,
        definition: &AzureDevOpsBuildDefinition,
        graph_authentication: Option<AzureBearerAuthenticationSelection>,
    ) -> Id {
        Id::new((
            "azure-devops-pipeline-variables",
            organization,
            project,
            definition.id,
            definition.revision,
            graph_authentication,
        ))
    }

    pub(crate) fn refresh_azure_devops_pipeline_variable_objects(
        &mut self,
        organization: &AzureDevOpsOrganizationUrl,
        project: AzureDevOpsProjectId,
        authentication: AzureDevOpsAuthSelection,
        definition: &AzureDevOpsBuildDefinition,
    ) {
        let graph_authentication =
            self.pipeline_variables_graph_authentication(organization, authentication);
        let id =
            Self::pipeline_variables_id(organization, project, definition, graph_authentication);
        self.load_azure_devops_pipeline_variable_objects(
            id,
            graph_authentication,
            definition,
            true,
        );
    }

    fn load_azure_devops_pipeline_variable_objects(
        &mut self,
        id: Id,
        authentication: Option<AzureBearerAuthenticationSelection>,
        definition: &AzureDevOpsBuildDefinition,
        refresh: bool,
    ) {
        let Some(authentication) = authentication else {
            return;
        };
        match self.azure.pipeline_variable_objects.get(&id) {
            Some(Loadable::Loading { .. }) => return,
            None | Some(Loadable::NotLoaded) => {}
            _ if !refresh => return,
            _ => {}
        }
        let ids = AzureDevOpsPipelineVariable::directory_ids(definition);
        if ids.is_empty() {
            return;
        }
        let _ = self.queue_entra_work(
            "Resolve Entra objects in pipeline variables",
            move |azure, load| {
                azure.pipeline_variable_objects.insert(id, load);
            },
            async move |executor| {
                let objects = EntraDirectoryObjectsByIdsRequest {
                    ids,
                    authentication,
                }
                .execute(&executor)
                .with_invalidation(refresh)
                .await?;
                Ok(objects
                    .into_iter()
                    .map(|object| (*object.id().as_ref(), object))
                    .collect())
            },
        );
    }

    fn pipeline_variables_graph_authentication(
        &self,
        organization: &AzureDevOpsOrganizationUrl,
        authentication: AzureDevOpsAuthSelection,
    ) -> Option<AzureBearerAuthenticationSelection> {
        let selection = match authentication {
            AzureDevOpsAuthSelection::Bearer(selection) => selection,
            AzureDevOpsAuthSelection::PersonalAccessToken { .. } => {
                let tenant_id = self
                    .azure_devops_organization_picker
                    .tracked_tenant(organization)?;
                self.account_picker
                    .catalogue
                    .as_ref()
                    .ok()?
                    .resolve(
                        None,
                        Some(&CloudTerrastodonAccountNamespace::Entra { tenant_id }),
                    )
                    .ok()?
                    .azure_bearer_selection(AuthSource::Auto)
                    .ok()?
            }
        };
        self.ready_azure_authentication_for(Some(selection))
    }
}
