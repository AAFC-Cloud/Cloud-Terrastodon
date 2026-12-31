use crate::app::MyApp;
use crate::favorite_dialog::FavoriteDialog;
use crate::notebook_cell::notebook_input::NotebookInput;
use crate::notebook_favorite_picker::NotebookFavoritePicker;
use crate::notebook_input_action::NotebookInputAction;
use crate::notebook_view::NotebookView;
use crate::notebook_workspace::NotebookWorkspace;
use crate::portal_tab_id::PortalTabId;
use crate::portal_tab_target::PortalTabTarget;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItem;
use cloud_terrastodon_shell::NavigationAddress;
use cloud_terrastodon_shell::NotebookCellId;
use cloud_terrastodon_shell::NotebookId;
use cloud_terrastodon_shell::PortalLocation;
use cloud_terrastodon_shell::ShellEntraGroupSelection;
use cloud_terrastodon_shell::SolicitCommand;
use eframe::egui::Button;
use eframe::egui::Id;
use eframe::egui::Ui;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use std::sync::Arc;
use uuid::Uuid;

/// An ephemeral link to one responder. A cell may issue several prompts over
/// its lifetime, so its UUID alone cannot authorize a variable assignment.
#[derive(Clone)]
pub(crate) struct NotebookReturn {
    pub notebook: NotebookId,
    pub cell: NotebookCellId,
    pub instance: Uuid,
    pub request: SolicitCommand,
    pub source: PortalTabId,
    pub epoch: u64,
    source_generation: u64,
    source_account_generation: u64,
    destination: Option<NavigationAddress>,
    destination_generation: u64,
    account_generation: u64,
}

impl NotebookReturn {
    pub(crate) fn new(
        notebook: NotebookId,
        cell: NotebookCellId,
        input: &NotebookInput,
        source: PortalTabId,
        source_generation: u64,
        source_account_generation: u64,
        epoch: u64,
    ) -> Self {
        Self {
            notebook,
            cell,
            instance: input.instance,
            request: input.request.clone(),
            source,
            source_generation,
            source_account_generation,
            epoch,
            destination: None,
            destination_generation: 0,
            account_generation: 0,
        }
    }

    pub fn reason(&self, address: &NavigationAddress, demo: bool) -> Option<&'static str> {
        if self.request.target.shape().is_type::<AzureDevOpsWorkItem>() {
            if demo {
                return Some("Work item capture is unavailable in demo mode");
            }
            if matches!(
                address,
                NavigationAddress::WorkItem { .. }
                    | NavigationAddress::Portal(PortalLocation::WorkItem { .. })
            ) {
                return None;
            }
            return Some("This prompt requires a work item");
        }
        if self
            .request
            .target
            .shape()
            .is_type::<ShellEntraGroupSelection>()
        {
            if demo {
                return Some("Demo mode only provides group summaries");
            }
            if address.single_group().is_some()
                || matches!(address, NavigationAddress::Selection { .. })
            {
                return None;
            }
            return Some("Choose a group or a saved group selection");
        }
        Some("No favorites can supply this type yet")
    }

    pub fn live(&self, app: &MyApp) -> bool {
        self.epoch == app.demo_workspace_epoch
            && app.executor.caller().is_human()
            && app.tabs.tab(self.source).is_none_or(|tab| {
                tab.meta.generation == self.source_generation
                    && tab.target() == &NotebookView::Editor.target(self.notebook)
                    && app
                        .azure_content_for_tab(self.source)
                        .is_some_and(|content| {
                            content.account_generation == self.source_account_generation
                        })
            })
            && app
                .notebooks
                .open
                .get(&self.notebook)
                .is_some_and(|workspace| self.waiting(workspace))
    }

    fn waiting(&self, workspace: &NotebookWorkspace) -> bool {
        workspace.id == self.notebook
            && workspace
                .cells
                .iter()
                .find(|cell| cell.cell_uuid == self.cell)
                .and_then(|cell| cell.solicitation.as_ref())
                .is_some_and(|input| input.instance == self.instance && input.waiting())
    }

    pub fn browsing(&self) -> bool {
        self.destination.is_none()
    }

    pub fn attach(
        mut self,
        app: &mut MyApp,
        tab: PortalTabId,
        destination: Option<NavigationAddress>,
    ) {
        if !self.live(app) {
            return;
        }
        let Some(view) = app.tabs.tab(tab) else {
            return;
        };
        let Some(content) = app.azure_content_for_tab(tab) else {
            return;
        };
        self.destination_generation = view.meta.generation;
        self.account_generation = content.account_generation;
        self.destination = destination;
        app.favorites.returns.insert(tab, self);
    }

    pub(crate) fn store(
        &self,
        workspace: &mut NotebookWorkspace,
        value: CliOutput,
    ) -> Result<String> {
        ensure!(self.waiting(workspace), "This input is no longer waiting");
        ensure!(
            self.request.accepts(&value),
            "The reviewed value does not match this input"
        );
        let index = workspace
            .index_of_cell(self.cell)
            .ok_or_else(|| eyre!("Input cell is closed"))?;
        let name = workspace.store_temporary(value);
        if let Some(input) = &mut workspace.cells[index].solicitation {
            // Consume this return link. A duplicate click cannot allocate another binding.
            input.instance = Uuid::new_v4();
            input.preselect(name.clone(), &workspace.variables);
        }
        Ok(name)
    }

    fn return_to_cell(&self, app: &mut MyApp, ui: &Ui) {
        let tab = if app.select_tab_for_navigation(self.source) {
            self.source
        } else {
            app.open_pane_tab_with(
                NotebookView::Editor.target(self.notebook),
                app.tabs.active_pane(),
                None,
                |_, _| {},
            )
        };
        ui.data_mut(|data| {
            data.insert_temp(Id::new(("return-to-input", tab, self.notebook)), self.cell)
        });
        ui.ctx().request_repaint();
    }
}

impl MyApp {
    pub(crate) fn handle_notebook_input_action(&mut self, notebook: NotebookId, ui: &mut Ui) {
        let Some(workspace) = self.notebooks.open.get_mut(&notebook) else {
            return;
        };
        let Some((cell, input, action)) = workspace.cells.iter_mut().find_map(|cell| {
            let input = cell.solicitation.as_mut()?;
            let action = input.launch.take()?;
            Some((cell.cell_uuid, input, action))
        }) else {
            return;
        };
        if !input.waiting() {
            return;
        }
        let source = self.tabs.active_id();
        // Supersede any earlier review of this same prompt without disturbing other prompts.
        self.favorites
            .returns
            .retain(|_, link| link.instance != input.instance);
        input.instance = Uuid::new_v4();
        let link = NotebookReturn::new(
            notebook,
            cell,
            input,
            source,
            self.tabs.active_meta().generation,
            self.azure.account_generation,
            self.demo_workspace_epoch,
        );
        if !link.live(self) {
            return;
        }
        match action {
            NotebookInputAction::Favorites => self.favorite_dialog(FavoriteDialog::Pick(Box::new(
                NotebookFavoritePicker::new(link),
            ))),
            NotebookInputAction::Browse(page) => {
                self.open_pane_tab_with(
                    PortalTabTarget::Page(page),
                    self.tabs.active_pane(),
                    Some(source),
                    move |app, tab| link.attach(app, tab, None),
                );
            }
        }
        ui.ctx().request_repaint();
    }

    pub(crate) fn reviewed_value(&self, address: &NavigationAddress) -> Option<CliOutput> {
        if self.egui_config.demo_mode {
            return None;
        }
        match address {
            NavigationAddress::WorkItem {
                organization,
                project,
                id,
                authentication,
            } => {
                let editor = self.azure.azure_devops_work_items.get(
                    organization,
                    *project,
                    *id,
                    *authentication,
                )?;
                let item = editor.item.as_loaded()?;
                (item.id == *id).then(|| CliOutput::facet(Arc::clone(item)))
            }
            NavigationAddress::Selection {
                group_ids,
                authentication,
            } => {
                if self.ready_azure_authentication() != Some(*authentication) {
                    return None;
                }
                let rows = self.azure.group_reviews.get(group_ids)?.as_loaded()?;
                if rows.len() != group_ids.len() || group_ids.is_empty() {
                    return None;
                }
                let groups = rows
                    .iter()
                    .zip(group_ids)
                    .map(|(row, id)| row.group().filter(|g| g.id == *id).cloned())
                    .collect::<Option<Vec<_>>>()?;
                Some(CliOutput::facet(ShellEntraGroupSelection::new(
                    *authentication,
                    groups,
                )))
            }
            other => {
                let (group_id, authentication) = other.single_group()?;
                if self.ready_azure_authentication() != Some(authentication) {
                    return None;
                }
                let group = self
                    .azure
                    .entra_directory
                    .group_details
                    .get(&group_id)?
                    .as_loaded()?;
                (group.id == group_id).then(|| {
                    CliOutput::facet(ShellEntraGroupSelection::new(
                        authentication,
                        vec![Arc::clone(group)],
                    ))
                })
            }
        }
    }

    pub(crate) fn show_notebook_return(
        &mut self,
        ui: &mut Ui,
        tab: PortalTabId,
        target: &PortalTabTarget,
    ) -> bool {
        let Some(link) = self.favorites.returns.get(&tab).cloned() else {
            return false;
        };
        if !link.live(self)
            || self.tabs.active_meta().generation != link.destination_generation
            || self.azure.account_generation != link.account_generation
            || link
                .destination
                .as_ref()
                .is_some_and(|address| self.current_navigation_address().as_ref() != Some(address))
        {
            self.favorites.returns.remove(&tab);
            return false;
        }
        if let Some(address) = &link.destination
            && !matches!(address, NavigationAddress::Group { .. })
            && let Some((group_id, _)) = address.single_group()
        {
            self.load_entra_directory(&PortalTabTarget::EntraGroup(group_id), false);
        }
        let value = link
            .destination
            .as_ref()
            .and_then(|address| self.reviewed_value(address));
        let closed = self.tabs.tab(link.source).is_none();
        let mut store = false;
        let mut back = false;
        ui.group(|ui| {
            ui.strong(format!(
                "{} · {} · {}",
                self.notebooks
                    .title_for(link.notebook)
                    .unwrap_or("Notebook"),
                link.request.name,
                link.request.target.shape()
            ));
            if let Some(address) = &link.destination {
                ui.label(address.scope_label());
                let label = if matches!(target, PortalTabTarget::AzureDevOpsWorkItem { .. }) {
                    ui.weak("Uses the last saved revision. Draft edits stay here.");
                    "Store as variable and return"
                } else {
                    "Store selection as variable and return"
                };
                store = ui
                    .add_enabled(
                        !closed
                            && value
                                .as_ref()
                                .is_some_and(|value| link.request.accepts(value)),
                        Button::new(label),
                    )
                    .on_disabled_hover_text(
                        "Wait for all requested records and verify the selected account.",
                    )
                    .clicked();
            } else {
                ui.label("Choose a compatible favorite in the bar to review it for this input.");
            }
            back = ui
                .button(if closed {
                    "Reopen original notebook"
                } else {
                    "Back without storing"
                })
                .clicked();
        });
        if store || back {
            self.favorites.returns.remove(&tab);
            if store
                && let Some(value) = value
                && let Some(workspace) = self.notebooks.open.get_mut(&link.notebook)
                && let Err(error) = link.store(workspace, value)
            {
                self.favorites.error = Some(error.to_string());
                return false;
            }
            link.return_to_cell(self, ui);
            return true;
        }
        false
    }
}
