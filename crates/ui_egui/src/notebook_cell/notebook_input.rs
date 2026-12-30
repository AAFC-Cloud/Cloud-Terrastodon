use crate::portal_page::PortalPage;
use crate::portal_tab_open::PortalTabOpen;
use crate::portal_tab_target::PortalTabTarget;
use crate::registry_view::RegistryView;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItem;
use cloud_terrastodon_shell::ShellEntraGroupSelection;
use cloud_terrastodon_shell::ShellVariables;
use cloud_terrastodon_shell::SolicitCommand;
use eframe::egui::Frame;
use eframe::egui::Ui;
use tokio::sync::oneshot;

/// One input prompt owned by the execution that requested it.
pub(crate) struct NotebookInput {
    request: SolicitCommand,
    selected: Option<String>,
    response: Option<oneshot::Sender<CliOutput>>,
}

impl NotebookInput {
    pub fn new(request: SolicitCommand) -> (Self, oneshot::Receiver<CliOutput>) {
        let (tx, rx) = oneshot::channel();
        (
            Self {
                request,
                selected: None,
                response: Some(tx),
            },
            rx,
        )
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
    ) -> (Option<PortalTabOpen>, bool) {
        let mut open = None;
        let mut cancel = false;
        if self.response.is_none() {
            ui.weak("Submitting input…");
            return (None, false);
        }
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
                    open = Some(PortalTabOpen::Current(PortalTabTarget::Page(page)));
                }
            });
            ui.weak(
                "Store a selection as a variable, then choose it here or drop it from Variables.",
            );
            let mut any = false;
            for (name, _) in variables.iter().filter(|(_, v)| self.request.accepts(v)) {
                any = true;
                ui.radio_value(&mut self.selected, Some(name.to_owned()), name);
            }
            if !any {
                ui.weak("No matching variables yet.");
            }
            let selected = self
                .selected
                .as_deref()
                .and_then(|name| variables.get(name))
                .filter(|v| self.request.accepts(v));
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(selected.is_some(), eframe::egui::Button::new("Submit"))
                    .clicked()
                    && let Some(value) = selected
                {
                    self.submit(value);
                }
                cancel = ui.button("Cancel").clicked();
            });
        });
        if let Some(name) = panel.response.dnd_release_payload::<String>()
            && variables
                .get(&name)
                .is_some_and(|v| self.request.accepts(v))
        {
            self.selected = Some((*name).clone());
        }
        (open, cancel)
    }
}
