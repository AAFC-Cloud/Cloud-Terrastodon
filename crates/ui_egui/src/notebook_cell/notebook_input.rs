use crate::notebook_input_action::NotebookInputAction;
use crate::notebook_view::NotebookView;
use crate::portal_page::PortalPage;
use crate::portal_tab_open::PortalTabOpen;
use crate::registry_view::RegistryView;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItem;
use cloud_terrastodon_shell::NotebookId;
use cloud_terrastodon_shell::ShellEntraGroupSelection;
use cloud_terrastodon_shell::ShellVariables;
use cloud_terrastodon_shell::SolicitCommand;
use eframe::egui::Frame;
use eframe::egui::Ui;
use tokio::sync::oneshot;
use uuid::Uuid;

/// One input prompt owned by the execution that requested it.
pub(crate) struct NotebookInput {
    pub instance: Uuid,
    pub request: SolicitCommand,
    pub launch: Option<NotebookInputAction>,
    generation: Option<u64>,
    focus_submit: bool,
    selected: Option<String>,
    response: Option<oneshot::Sender<CliOutput>>,
}

impl NotebookInput {
    pub fn new(request: SolicitCommand) -> (Self, oneshot::Receiver<CliOutput>) {
        let (tx, rx) = oneshot::channel();
        (
            Self {
                instance: Uuid::new_v4(),
                request,
                launch: None,
                generation: None,
                focus_submit: false,
                selected: None,
                response: Some(tx),
            },
            rx,
        )
    }

    pub fn waiting(&self) -> bool {
        self.response
            .as_ref()
            .is_some_and(|sender| !sender.is_closed())
    }

    pub fn preselect(&mut self, name: String, variables: &ShellVariables) {
        self.generation = variables.binding_generation(&name);
        self.selected = Some(name);
        self.focus_submit = true;
    }

    pub fn validate_selection(&mut self, variables: &ShellVariables) {
        if let Some(name) = &self.selected
            && (self.generation.is_none() || variables.binding_generation(name) != self.generation)
        {
            self.selected = None;
            self.generation = None;
            self.focus_submit = false;
        }
    }

    pub(super) fn selected_value<'a>(
        &self,
        variables: &'a ShellVariables,
    ) -> Option<&'a CliOutput> {
        self.selected
            .as_deref()
            .filter(|name| {
                self.generation.is_some() && self.generation == variables.binding_generation(name)
            })
            .and_then(|name| variables.get(name))
            .filter(|v| self.request.accepts(v))
    }

    pub(super) fn submit(&mut self, value: &CliOutput) -> bool {
        self.request.accepts(value)
            && self
                .response
                .take()
                .is_some_and(|tx| tx.send(value.clone_value()).is_ok())
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        variables: &ShellVariables,
        notebook: Option<NotebookId>,
    ) -> (Option<PortalTabOpen>, bool) {
        let mut open = None;
        let mut cancel = false;
        if self.response.is_none() {
            ui.weak("Submitting input…");
            return (None, false);
        }
        self.validate_selection(variables);
        let shape = self.request.target.shape();
        let browse = if shape.is_type::<ShellEntraGroupSelection>() {
            Some(PortalPage::EntraGroups)
        } else if shape.is_type::<AzureDevOpsWorkItem>() {
            Some(PortalPage::AzureDevOpsOrganizations)
        } else {
            None
        };
        let panel = Frame::group(ui.style()).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.strong(format!("Choose a value for {}", self.request.name));
                if ui.link(shape.to_string()).clicked() {
                    open = Some(PortalTabOpen::Current(
                        RegistryView::Definition(self.request.target).target(),
                    ));
                }
                if let Some(page) = browse
                    && ui.button("Browse…").clicked()
                {
                    self.launch = Some(NotebookInputAction::Browse(page));
                }
                if ui.button("Favorites…").clicked() {
                    self.launch = Some(NotebookInputAction::Favorites);
                }
            });
            ui.weak(
                "Store a selection as a variable, then choose it here or drop it from Variables.",
            );
            let mut any = false;
            for (name, _) in variables.iter().filter(|(_, v)| self.request.accepts(v)) {
                any = true;
                if ui
                    .radio_value(&mut self.selected, Some(name.to_owned()), name)
                    .clicked()
                {
                    self.generation = variables.binding_generation(name);
                }
            }
            if !any {
                ui.weak("No matching variables yet.");
            }
            let selected = self.selected_value(variables);
            ui.horizontal(|ui| {
                let submit =
                    ui.add_enabled(selected.is_some(), eframe::egui::Button::new("Submit"));
                if std::mem::take(&mut self.focus_submit) {
                    submit.request_focus();
                    submit.scroll_to_me(Some(eframe::egui::Align::Center));
                    ui.ctx().request_repaint();
                }
                if submit.clicked()
                    && let Some(value) = selected
                {
                    self.submit(value);
                }
                cancel = ui.button("Cancel").clicked();
                if let Some(id) = notebook
                    && ui.link("Variables").clicked()
                {
                    open = Some(PortalTabOpen::Background(
                        NotebookView::Variables.target(id),
                    ));
                }
            });
        });
        if let Some(name) = panel.response.dnd_release_payload::<String>()
            && variables
                .get(&name)
                .is_some_and(|v| self.request.accepts(v))
        {
            self.preselect((*name).clone(), variables);
        }
        (open, cancel)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notebook_return::NotebookReturn;
    use crate::notebook_workspace::NotebookWorkspace;
    use crate::portal_tab_id::PortalTabId;
    use crate::reflected_value::tests::selected_entra_group_fixture;
    use cloud_terrastodon_execution::ExecutionOrigin;
    use cloud_terrastodon_registry::RegisteredShape;
    use cloud_terrastodon_shell::NotebookStore;
    use eframe::egui::Context;
    use eyre::Result;
    use facet::Facet;

    #[test]
    fn favorites_returns_bind_only_the_waiting_instance_and_exact_variable() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = NotebookStore::new(dir.path().join("notebooks"));
        let ctx = Context::default();
        let (account, group) = selected_entra_group_fixture()?;
        let selection = CliOutput::facet(ShellEntraGroupSelection::new(account, vec![group]));
        let create = |name: &str, tab| {
            let id = store.create(name, ExecutionOrigin::User)?.id;
            let mut workspace = NotebookWorkspace::from_snapshot(&ctx, store.snapshot(id, None)?);
            workspace.add_cell(false);
            let cell = &mut workspace.cells[0];
            let (input, rx) = NotebookInput::new(SolicitCommand {
                name: "temp1".into(),
                as_keyword: "as".into(),
                target: RegisteredShape::from_shape(<ShellEntraGroupSelection>::SHAPE),
            });
            let link = NotebookReturn::new(id, cell.cell_uuid, &input, PortalTabId(tab), 0, 0, 0);
            cell.solicitation = Some(input);
            workspace.variables.set("temp2", CliOutput::facet(11_u64))?;
            eyre::Ok((workspace, link, rx))
        };
        let (mut a, first, mut rx) = create("A", 1)?;
        let (mut b, second, other) = create("B", 2)?;
        assert!(first.store(&mut b, selection.clone_value()).is_err());
        let hidden = selection
            .clone_value()
            .with_provenance(cloud_terrastodon_execution::ValueProvenance::new().mark_hidden());
        let name = second.store(&mut b, hidden)?;
        assert!(
            b.variables
                .get(&name)
                .unwrap()
                .provenance()
                .has_hidden_content()
        );
        let mut agent = b.variables.clone();
        agent.restrict_for_agent();
        assert!(agent.get(&name).is_none());
        assert_eq!(name, "temp3");
        assert!(b.variables.get("temp1").is_none());
        assert!(second.store(&mut b, selection.clone_value()).is_err());
        let name = first.store(&mut a, selection.clone_value())?;
        a.variables.set("unrelated", CliOutput::facet(7_u64))?;
        let input = a.cells[0].solicitation.as_mut().unwrap();
        input.validate_selection(&a.variables);
        assert!(input.selected_value(&a.variables).is_some());
        a.variables.set(&name, selection.clone_value())?;
        input.validate_selection(&a.variables);
        assert!(input.selected_value(&a.variables).is_none());
        input.preselect(name.clone(), &a.variables);
        a.variables.rename(&name, "renamed")?;
        input.validate_selection(&a.variables);
        assert!(input.selected_value(&a.variables).is_none());
        input.preselect("renamed".into(), &a.variables);
        a.variables.remove("renamed");
        input.validate_selection(&a.variables);
        assert!(input.selected_value(&a.variables).is_none());
        assert!(rx.try_recv().is_err());
        drop(other);
        assert!(!b.cells[0].solicitation.as_ref().unwrap().waiting());
        let (mut c, third, receiver) = create("C", 3)?;
        drop(receiver);
        assert!(third.store(&mut c, selection).is_err());
        assert!(c.variables.get("temp3").is_none());
        Ok(())
    }
}
