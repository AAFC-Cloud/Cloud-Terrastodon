use crate::app::MyApp;
use crate::diagnostic_page::show_diagnostic;
use crate::entra_directory_ui::entra_group_columns;
use crate::reflected_table::ReflectedTable;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_azure::EntraGroupId;
use cloud_terrastodon_azure::EntraGroupLookup;
use cloud_terrastodon_azure::EntraGroupSelectionRequest;
use cloud_terrastodon_command::app_work::Loadable;
use cloud_terrastodon_command::app_work::LoadableWorkBuilder;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_shell::ShellEntraGroupSelection;
use eframe::egui::Button;
use eframe::egui::Ui;
use std::time::Instant;

impl MyApp {
    pub(crate) fn load_group_selection(
        &mut self,
        ids: &[EntraGroupId],
        authentication: AzureBearerAuthenticationSelection,
        refresh: bool,
    ) {
        if self.ready_azure_authentication() != Some(authentication)
            || ids.is_empty()
            || self
                .azure
                .group_reviews
                .get(ids)
                .is_some_and(|result| matches!(result, Loadable::Loading { .. }) || !refresh)
        {
            return;
        }
        let request = EntraGroupSelectionRequest {
            group_ids: ids.to_vec(),
            authentication,
        };
        let generation = self.azure.account_generation;
        let key = ids.to_vec();
        let executor = self.executor.clone();
        let work_cache = self.work_cache.clone();
        let cancellation = executor.cancellation().clone();
        let started_at = Instant::now();
        let queued = LoadableWorkBuilder::<MyApp, _>::new()
            .description("Review selected Entra groups")
            .setter(move |app, result| {
                if let Some(content) = app.azure_content_mut(generation) {
                    content.group_reviews.insert(key.clone(), result);
                }
            })
            .work(async move |scope| {
                let executor = work_cache.job_executor(&executor.with_cancellation_scope(scope))?;
                request.execute(&executor).with_invalidation(refresh).await
            })
            .build()
            .enqueue(
                &self.work_tracker.clone(),
                self.tx.clone(),
                self,
                &cancellation,
            );
        if let Err(error) = queued {
            self.azure.group_reviews.insert(
                ids.to_vec(),
                Loadable::Failed {
                    error: error.into(),
                    started_at,
                    finished_at: Instant::now(),
                },
            );
        }
    }

    pub(crate) fn show_group_selection_review(
        &mut self,
        ui: &mut Ui,
        group_ids: Vec<EntraGroupId>,
        authentication: AzureBearerAuthenticationSelection,
    ) {
        ui.heading("Review Entra groups");
        ui.label(format!("{} requested · {authentication}", group_ids.len()));
        if self.ready_azure_authentication() != Some(authentication)
            || !self.demo_allows_account(authentication.account_id)
            || !self.demo_allows_tenant(authentication.tenant_id)
        {
            ui.label("Choose the saved account and tenant to review this selection.");
            return;
        }
        self.load_group_selection(&group_ids, authentication, false);
        let rows = match self.azure.group_reviews.get(&group_ids) {
            Some(Loadable::Loaded { value, .. }) => value,
            Some(Loadable::Failed { error, .. }) => {
                ui.label("The selection could not be read.");
                if !self.egui_config.demo_mode {
                    show_diagnostic(ui, error);
                }
                if ui.button("Retry").clicked() {
                    self.load_group_selection(&group_ids, authentication, true);
                }
                return;
            }
            _ => {
                ui.spinner();
                return;
            }
        };
        let complete = rows.len() == group_ids.len()
            && rows
                .iter()
                .zip(&group_ids)
                .all(|(row, id)| row.group().is_some_and(|group| group.id == *id));
        let id = ui.make_persistent_id((
            "review-groups",
            self.tabs.active_id(),
            self.azure.account_generation,
            &group_ids,
        ));
        if !complete {
            ui.label("Resolve every group before storing this selection.");
            let failures: Vec<_> = rows.iter().filter(|row| row.group().is_none()).collect();
            let height = ui.text_style_height(&eframe::egui::TextStyle::Body);
            eframe::egui::ScrollArea::vertical()
                .id_salt(id.with("errors"))
                .max_height(130.)
                .show_rows(ui, height, failures.len(), |ui, range| {
                    for row in &failures[range] {
                        ui.label(match row {
                            EntraGroupLookup::Found(_) => continue,
                            EntraGroupLookup::Missing(id) => format!("{id} · Not found (404)"),
                            EntraGroupLookup::Denied(id) => format!("{id} · Access denied (403)"),
                            EntraGroupLookup::Failed { id, status } => {
                                format!("{id} · Request failed ({status})")
                            }
                        });
                    }
                });
            if ui.button("Retry with refresh").clicked() {
                self.load_group_selection(&group_ids, authentication, true);
                return;
            }
        }
        let demo = self.egui_config.demo_mode;
        let selection = || {
            ShellEntraGroupSelection::new(
                authentication,
                rows.iter()
                    .filter_map(|result| result.group().cloned())
                    .collect(),
            )
        };
        let store = self.notebooks.show_store_variable(
            ui,
            id.with("store"),
            Button::new("Store selection as variable"),
            "Store these groups in the active notebook.",
            complete.then_some(|| {
                let value = selection();
                if demo {
                    CliOutput::facet(value.into_demo_selection())
                } else {
                    CliOutput::facet(value)
                }
            }),
        );
        if let Some((open, notebook, name)) = store {
            self.open_notebook_variable(open, notebook, name, ui.ctx());
            return;
        }
        let columns = entra_group_columns(demo);
        if let Some(open) = ReflectedTable::new(id, &columns).show_explorable_matching(
            ui,
            rows.iter().filter_map(|row| row.group().map(AsRef::as_ref)),
            |group| id.with(group.id),
            &mut self.azure.checkboxes,
            |_, _| false,
        ) {
            open.with_directory_account(Some(authentication))
                .apply(self);
        }
    }
}
