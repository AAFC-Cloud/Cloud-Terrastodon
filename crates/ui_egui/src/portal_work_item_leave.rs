use crate::app::MyApp;
use crate::portal_tab_id::PortalTabId;
use crate::portal_tab_target::PortalTabTarget;
use eframe::egui::Context;
use eframe::egui::Id;
use eframe::egui::Modal;
use eframe::egui::Ui;
use eframe::egui::ViewportCommand;

/// An action that would leave or close an edited work item. The action is
/// replayed only after the save completes or the user discards the draft.
pub(crate) struct PortalWorkItemLeave {
    tabs: Vec<PortalTabId>,
    proceed: Box<dyn FnOnce(&mut MyApp)>,
}

impl MyApp {
    pub(crate) fn confirm_work_item_leave(
        &mut self,
        tabs: impl IntoIterator<Item = PortalTabId>,
        proceed: impl FnOnce(&mut Self) + 'static,
    ) -> bool {
        let tabs = self.protected_work_item_tabs(tabs);
        if tabs.is_empty() {
            proceed(self);
            return true;
        }
        self.defer_work_item_leave(tabs, proceed);
        false
    }

    fn defer_work_item_leave(
        &mut self,
        tabs: Vec<PortalTabId>,
        proceed: impl FnOnce(&mut Self) + 'static,
    ) {
        self.work_item_leave
            .get_or_insert_with(|| PortalWorkItemLeave {
                tabs,
                proceed: Box::new(proceed),
            });
    }

    fn protected_work_item_tabs(
        &self,
        tabs: impl IntoIterator<Item = PortalTabId>,
    ) -> Vec<PortalTabId> {
        tabs.into_iter()
            .filter(|&tab| {
                let (edited, saving) = self.work_item_tab_status(tab);
                edited || saving
            })
            .collect()
    }

    pub(crate) fn work_item_tab_status(&self, tab: PortalTabId) -> (bool, bool) {
        let Some(PortalTabTarget::AzureDevOpsWorkItem {
            organization,
            project,
            id,
        }) = self.tabs.tab(tab).map(|tab| tab.target())
        else {
            return (false, false);
        };
        let Some(content) = self.azure_content_for_tab(tab) else {
            return (false, false);
        };
        (
            self.has_unsaved_azure_devops_work_item_in(content, organization, *project, *id),
            self.is_saving_azure_devops_work_item_in(content, organization, *project, *id),
        )
    }

    pub(crate) fn select_tab_for_navigation(&mut self, tab: PortalTabId) -> bool {
        if self.tabs.active_id() != tab {
            let Some(index) = self.tabs.index_of(tab) else {
                return false;
            };
            self.tabs.select(index);
            self.sync_azure_content();
        }
        true
    }

    pub(crate) fn guard_work_item_window_close(&mut self, context: &Context) {
        if self.executor.cancellation().is_cancelled()
            || !context.input(|input| input.viewport().close_requested())
        {
            return;
        }
        let tabs = self.protected_work_item_tabs(self.tabs.iter().map(|(_, tab, _)| tab.id));
        if tabs.is_empty() {
            return;
        }
        context.send_viewport_cmd(ViewportCommand::CancelClose);
        let context = context.clone();
        self.defer_work_item_leave(tabs, move |_| {
            context.send_viewport_cmd(ViewportCommand::Close);
        });
    }

    pub(crate) fn show_work_item_leave_prompt(&mut self, ui: &Ui) {
        let Some(pending) = &self.work_item_leave else {
            return;
        };
        let mut edited = 0;
        let mut saving = false;
        for &tab in &pending.tabs {
            let (tab_edited, tab_saving) = self.work_item_tab_status(tab);
            edited += usize::from(tab_edited);
            saving |= tab_saving;
        }

        if edited != 0 || saving {
            let modal = Modal::new(Id::new("work-item-leave")).show(ui.ctx(), |ui| {
                if saving {
                    ui.heading("Saving work-item changes");
                    ui.spinner();
                } else {
                    ui.heading("Discard unsaved changes?");
                    ui.label(if edited == 1 {
                        "One work item has unsaved edits.".to_owned()
                    } else {
                        format!("{edited} work items have unsaved edits.")
                    });
                }
                ui.horizontal(|ui| {
                    let stay = ui.button("Keep editing").clicked();
                    let discard = !saving && ui.button("Discard changes").clicked();
                    (stay, discard)
                })
                .inner
            });
            if modal.inner.0 || modal.should_close() {
                self.work_item_leave = None;
                return;
            }
            if !modal.inner.1 {
                return;
            }
        }

        if let Some(pending) = self.work_item_leave.take() {
            for tab in pending.tabs {
                if self.work_item_tab_status(tab).0
                    && let Some(PortalTabTarget::AzureDevOpsWorkItem {
                        organization,
                        project,
                        id,
                    }) = self.tabs.tab(tab).map(|tab| tab.target().clone())
                {
                    self.discard_azure_devops_work_item_edits(tab, &organization, project, id);
                }
            }
            (pending.proceed)(self);
            ui.ctx().request_repaint();
        }
    }
}
