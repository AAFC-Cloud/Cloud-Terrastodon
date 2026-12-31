use crate::app::MyApp;
use crate::azure_devops_organization_picker::AzureDevOpsOrganizationPicker;
use crate::background_load::launch;
use crate::background_load::receive;
use crate::favorite_dialog::FavoriteDialog;
use crate::navigation_disposition::NavigationDisposition;
use crate::navigation_visit::NavigationVisit;
use crate::notebook_return::NotebookReturn;
use crate::portal_address_format::PortalAddressFormat;
use crate::portal_omnibox::PortalOmnibox;
use crate::portal_page::PortalPage;
use crate::portal_tab_id::PortalTabId;
use crate::portal_tab_open::PortalTabOpen;
use crate::portal_tab_target::PortalTabTarget;
use cloud_terrastodon_auth_types::AuthSource;
use cloud_terrastodon_auth_types::AzureDevOpsAuthSelection;
use cloud_terrastodon_azure::AzureTenantId;
use cloud_terrastodon_azure_devops::AzureDevOpsProjectArgument;
use cloud_terrastodon_azure_devops::AzureDevOpsProjectId;
use cloud_terrastodon_azure_devops::AzureDevOpsProjectsListRequest;
use cloud_terrastodon_command::app_work::Loadable;
use cloud_terrastodon_command::app_work::LoadableWorkBuilder;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_shell::FavoriteId;
use cloud_terrastodon_shell::NavigationAddress;
use cloud_terrastodon_shell::PortalLocation;
use cloud_terrastodon_shell::PortalTenantHint;
use eframe::egui::Id;
use eframe::egui::Modal;
use eframe::egui::Ui;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use std::borrow::Cow;
use std::sync::mpsc::Receiver;
use teamy_cancellation::CancellationToken;
use uuid::Uuid;

/// One explicit navigation, tied to its initiating visit. Only a matching
/// completion may resume it. Dropping a pending lookup cancels its linked work.
pub(crate) struct PendingNavigation {
    id: Uuid,
    tab: PortalTabId,
    epoch: u64,
    generation: u64,
    account_generation: u64,
    previous: PortalTabTarget,
    address: NavigationAddress,
    disposition: NavigationDisposition,
    draft: Option<(Id, String)>,
    favorite: Option<FavoriteId>,
    prompt: Option<NotebookReturn>,
    selected: Option<AzureDevOpsAuthSelection>,
    repair: bool,
    project: Loadable<AzureDevOpsProjectId>,
    journal: Option<Receiver<Result<()>>>,
    cancel: Option<CancellationToken>,
    error: Option<String>,
}

impl Drop for PendingNavigation {
    fn drop(&mut self) {
        if let Some(token) = self.cancel.take() {
            token.request_cancel("Location lookup closed");
        }
    }
}

impl PendingNavigation {
    pub fn new(
        app: &MyApp,
        address: NavigationAddress,
        disposition: NavigationDisposition,
        draft: Option<(Id, String)>,
    ) -> Option<Self> {
        let tab = app.tabs.active_id();
        let previous = app.tabs.tab(tab)?;
        Some(Self {
            tab,
            id: Uuid::new_v4(),
            epoch: app.demo_workspace_epoch,
            generation: previous.meta.generation,
            account_generation: app.azure.account_generation,
            previous: previous.target().clone(),
            address,
            disposition,
            draft,
            favorite: None,
            prompt: None,
            selected: None,
            repair: false,
            project: Loadable::NotLoaded,
            journal: None,
            cancel: None,
            error: None,
        })
    }

    pub fn valid(&self, app: &MyApp, ui: &Ui) -> bool {
        self.prompt.as_ref().is_none_or(|link| link.live(app))
            && self.epoch == app.demo_workspace_epoch
            && app.tabs.tab(self.tab).is_some_and(|tab| {
                tab.meta.generation == self.generation && tab.target() == &self.previous
            })
            && app
                .azure_content_for_tab(self.tab)
                .is_some_and(|content| content.account_generation == self.account_generation)
            && self.favorite.is_none_or(|id| {
                app.favorites
                    .library
                    .favorite(id)
                    .is_some_and(|f| f.address == self.address)
            })
            && self.draft.as_ref().is_none_or(|(id, text)| {
                ui.data(|d| d.get_temp::<PortalOmnibox>(*id))
                    .is_some_and(|edit| edit.draft.as_ref() == Some(text))
            })
    }

    fn lookup_project(
        &mut self,
        app: &mut MyApp,
        auth_selection: AzureDevOpsAuthSelection,
    ) -> Result<()> {
        let NavigationAddress::Portal(PortalLocation::WorkItem {
            organization,
            project,
            ..
        }) = &self.address
        else {
            return Ok(());
        };
        let request = AzureDevOpsProjectsListRequest {
            org_url: Cow::Owned(organization.clone()),
            auth_selection,
        };
        let project = project.clone();
        let executor = app.executor.clone();
        let cancellation = executor.cancellation().clone();
        let cache = app.work_cache.clone();
        let tab = self.tab;
        let id = self.id;
        self.project = Loadable::Loading {
            started_at: std::time::Instant::now(),
        };
        self.cancel = Some(
            LoadableWorkBuilder::<MyApp, _>::new()
                .description("Resolve a DevOps project for navigation")
                .setter(move |app, result| {
                    if let Some(pending) = app.favorites.navigation.get_mut(&tab)
                        && pending.id == id
                    {
                        pending.project = result;
                    } else if let Some(pending) =
                        app.favorites.dialogs.values_mut().find_map(|dialog| {
                            let FavoriteDialog::OpenAll(batch) = dialog else {
                                return None;
                            };
                            batch.pending.as_mut().filter(|pending| pending.id == id)
                        })
                    {
                        pending.project = result;
                    }
                })
                .work(async move |scope| {
                    let executor = cache.job_executor(&executor.with_cancellation_scope(scope))?;
                    let projects = request.execute(&executor).await?;
                    project
                        .matching_id(projects.iter().map(AsRef::as_ref))?
                        .ok_or_else(|| eyre!("Project unavailable in the selected organization"))
                })
                .build()
                .enqueue_cancellable(
                    &app.work_tracker.clone(),
                    app.tx.clone(),
                    app,
                    &cancellation,
                )?,
        );
        Ok(())
    }

    /// Check local existence only on activation, without replaying events,
    /// restoring values or creating a workspace. A canceled open drops its receiver.
    fn journal_available(&mut self, app: &MyApp, ui: &Ui) -> Result<bool> {
        if self.journal.is_none() {
            self.journal = Some(match self.address {
                NavigationAddress::Notebook { notebook, .. } => {
                    let path = app.notebooks.store().notebook_path(notebook);
                    launch(ui, move || {
                        ensure!(
                            path.is_file(),
                            "This notebook is missing or unavailable in the current workspace"
                        );
                        Ok(())
                    })
                }
                NavigationAddress::Chat { chat, .. } => {
                    let store = app.agent_chat.approval_store().chats();
                    launch(ui, move || {
                        ensure!(
                            store.exists(chat),
                            "This chat is missing or unavailable in the current workspace"
                        );
                        Ok(())
                    })
                }
                _ => return Ok(true),
            });
        }
        if let Some(result) = receive(&mut self.journal) {
            result?;
            Ok(true)
        } else {
            Ok(false)
        }
    }

    pub fn resolve(&mut self, app: &mut MyApp, ui: &mut Ui) -> Result<Option<NavigationVisit>> {
        if !self.journal_available(app, ui)? {
            ui.spinner();
            return Ok(None);
        }
        if self.address.organization().is_some()
            && !app.show_tracked_azure_devops_organizations_status(ui)
        {
            return Ok(None);
        }
        app.require_known_organization(&self.address)?;
        let portable = matches!(self.address, NavigationAddress::Portal(_));
        if !portable && !self.repair {
            let visit = NavigationVisit::new(&self.address, None)?;
            visit.check(app)?;
            return Ok(Some(visit));
        }
        if self.selected.is_none() {
            let choices = app.location_accounts(&self.address);
            if !self.repair && !app.requires_location_choice(&self.address) {
                self.selected = app
                    .active_location_account(&self.address)
                    .filter(|active| choices.iter().any(|(auth, _)| auth == active))
                    .or({
                        if let [(only, _)] = choices.as_slice() {
                            Some(*only)
                        } else {
                            None
                        }
                    });
            }
            if self.selected.is_none() {
                ui.label(if self.repair {
                    "Choose a replacement. This opens once. Edit the favorite to save the new account."
                } else {
                    "Choose an account for this link."
                });
                if choices.is_empty() {
                    ui.label("No eligible account. Sign in or check the tenant and organization.");
                }
                for (scope, label) in choices {
                    if ui.button(label).clicked() {
                        self.selected = Some(scope);
                    }
                }
                return Ok(None);
            }
        }
        let Some(scope) = self.selected else {
            return Ok(None);
        };
        ensure!(
            app.location_accounts(&self.address)
                .iter()
                .any(|(auth, _)| *auth == scope),
            "The selected account is no longer eligible"
        );
        let project_id = if let NavigationAddress::Portal(PortalLocation::WorkItem {
            project: AzureDevOpsProjectArgument::Name(_),
            ..
        }) = &self.address
        {
            if let Some(id) = app.loaded_location_project(&self.address, scope)? {
                Some(id)
            } else {
                match &self.project {
                    Loadable::NotLoaded => {
                        self.lookup_project(app, scope)?;
                        return Ok(None);
                    }
                    Loadable::Loading { .. } => {
                        ui.spinner();
                        ui.label("Resolving project…");
                        return Ok(None);
                    }
                    Loadable::Loaded { value, .. } => Some(*value),
                    Loadable::Failed { .. } => {
                        return Err(eyre!(
                            "Unable to resolve the project. Check its name and your access."
                        ));
                    }
                }
            }
        } else {
            None
        };
        let resolved = self.address.with_scope(scope, project_id)?;
        let visit = NavigationVisit::new(
            &resolved,
            if portable {
                self.address.portable()
            } else {
                None
            },
        )?;
        visit.check(app)?;
        Ok(Some(visit))
    }

    fn open(&self, app: &mut MyApp, ui: &Ui, visit: NavigationVisit) {
        let target = visit.target.clone();
        let ctx = ui.ctx().clone();
        let draft = self.draft.clone();
        let format = if visit.origin.is_some() {
            PortalAddressFormat::PortalUrl
        } else {
            PortalAddressFormat::Cli
        };
        let after = move |_app: &mut MyApp, tab| {
            ctx.data_mut(|d| {
                if let Some((id, text)) = draft
                    && d.get_temp::<PortalOmnibox>(id)
                        .is_some_and(|edit| edit.draft == Some(text))
                {
                    d.remove::<PortalOmnibox>(id);
                }
                d.insert_temp(Id::new(("open-address-format", tab)), format);
            });
            ctx.request_repaint();
        };
        if let Some(link) = self.prompt.clone() {
            app.open_pane_tab_with(
                target,
                app.tabs.active_pane(),
                Some(self.tab),
                move |app, tab| {
                    visit.seed(app, tab);
                    after(app, tab);
                    if let Some(address) = app.current_navigation_address()
                        && link.reason(&address, app.egui_config.demo_mode).is_none()
                    {
                        app.favorites
                            .returns
                            .retain(|_, other| other.instance != link.instance);
                        link.attach(app, tab, Some(address));
                    }
                },
            );
            return;
        }
        let open = match self.disposition {
            NavigationDisposition::Current => PortalTabOpen::Current(target),
            NavigationDisposition::Background => PortalTabOpen::Background(target),
            NavigationDisposition::Split(side) => PortalTabOpen::Split { target, side },
            NavigationDisposition::Pane(pane, side) => {
                if app.tabs.pane_window(pane).is_none() {
                    app.favorites.error = Some("The destination pane closed.".into());
                    return;
                }
                let configure = move |app: &mut MyApp, tab| {
                    visit.seed(app, tab);
                    after(app, tab);
                };
                if let Some(side) = side {
                    app.open_split_tab_with(target, pane, side, Some(self.tab), configure);
                } else {
                    app.open_pane_tab_with(target, pane, Some(self.tab), configure);
                }
                return;
            }
            NavigationDisposition::Window(position, size) => {
                app.open_new_window_tab_with(
                    target,
                    position,
                    size,
                    Some(self.tab),
                    move |app, tab| {
                        visit.seed(app, tab);
                        after(app, tab);
                    },
                );
                return;
            }
        };
        let saved = self.favorite.map(|id| (id, self.address.clone()));
        let source = self.tab;
        let generation = self.account_generation;
        let edit = self.draft.clone();
        let ctx = ui.ctx().clone();
        visit.open(
            app,
            open,
            move |app| {
                app.azure_content_for_tab(source)
                    .is_some_and(|content| content.account_generation == generation)
                    && saved.is_none_or(|(id, address)| {
                        app.favorites
                            .library
                            .favorite(id)
                            .is_some_and(|item| item.address == address)
                    })
                    && edit.is_none_or(|(id, text)| {
                        ctx.data(|d| d.get_temp::<PortalOmnibox>(id))
                            .is_some_and(|edit| edit.draft == Some(text))
                    })
            },
            after,
        );
    }
}

impl MyApp {
    pub(crate) fn require_known_organization(&self, address: &NavigationAddress) -> Result<()> {
        if let Some(organization) = address.organization() {
            ensure!(
                organization.collection_name().is_none()
                    || self
                        .azure_devops_organization_picker
                        .tracked_organization(organization)
                        .is_some(),
                "This DevOps Server collection is not tracked. Add it in Organizations first."
            );
        }
        Ok(())
    }

    pub(crate) fn parse_location(&self, text: &str) -> Result<NavigationAddress> {
        NavigationAddress::parse_with(text, |alias, namespace, _| {
            let catalogue = self
                .account_picker
                .catalogue
                .as_ref()
                .map_err(|_| eyre!("Account catalogue unavailable"))?;
            Ok(catalogue.resolve(Some(alias), Some(&namespace))?.id)
        })
    }

    fn portal_tenant(&self, address: &NavigationAddress) -> Option<AzureTenantId> {
        if let NavigationAddress::Portal(PortalLocation::ResourceGroup {
            resource_group,
            tenant,
        }) = address
        {
            match tenant {
                Some(PortalTenantHint::Id(id)) => Some(*id),
                Some(PortalTenantHint::Domain(domain)) => self
                    .tenant_manager
                    .tracked_tenants()
                    .iter()
                    .find(|(_, names)| {
                        names
                            .iter()
                            .any(|alias| alias.as_str().eq_ignore_ascii_case(domain))
                    })
                    .map(|(tenant, _)| *tenant),
                None => self
                    .azure
                    .subscriptions
                    .as_loaded()?
                    .iter()
                    .find(|subscription| subscription.id == resource_group.subscription_id)
                    .map(|subscription| subscription.tenant_id),
            }
        } else if let Some(org) = address.organization() {
            self.azure_devops_organization_picker.tracked_tenant(org)
        } else if let Some(AzureDevOpsAuthSelection::Bearer(bearer)) = address.authentication() {
            // A replacement credential cannot move an Entra object to another tenant.
            Some(bearer.tenant_id)
        } else {
            None
        }
    }

    pub(crate) fn requires_location_choice(&self, address: &NavigationAddress) -> bool {
        matches!(
            address,
            NavigationAddress::Portal(PortalLocation::ResourceGroup { .. })
        ) && self.portal_tenant(address).is_none()
    }

    pub(crate) fn active_location_account(
        &self,
        address: &NavigationAddress,
    ) -> Option<AzureDevOpsAuthSelection> {
        match address.organization() {
            Some(org) => self.ready_azure_devops_authentication_for(org),
            None => self.ready_azure_authentication().map(Into::into),
        }
    }

    pub(crate) fn location_accounts(
        &self,
        address: &NavigationAddress,
    ) -> Vec<(AzureDevOpsAuthSelection, String)> {
        let mut choices = Vec::new();
        let Ok(catalogue) = &self.account_picker.catalogue else {
            return choices;
        };
        let tenant = self.portal_tenant(address);
        if self.account_operation.is_some() {
            return choices;
        }
        for account in &catalogue.accounts {
            if !self.demo_allows_account(account.id) {
                continue;
            }
            if let Some(org) = address.organization()
                && AzureDevOpsOrganizationPicker::has_active_pat(account, org)
            {
                choices.push((
                    AzureDevOpsAuthSelection::PersonalAccessToken {
                        account_id: account.id,
                    },
                    format!("{} · PAT", account.alias),
                ));
            }
            for source in [
                AuthSource::Browser,
                AuthSource::AzureCli,
                AuthSource::WorkloadIdentity,
            ] {
                if let Ok(bearer) = account.azure_bearer_selection(source)
                    && tenant.is_none_or(|id| id == bearer.tenant_id)
                    && self.demo_allows_tenant(bearer.tenant_id)
                    && self.ready_azure_authentication_for(Some(bearer)) == Some(bearer)
                {
                    choices.push((
                        bearer.into(),
                        format!(
                            "{} · {} · {}",
                            account.alias, bearer.auth_source, bearer.tenant_id
                        ),
                    ));
                }
            }
        }
        choices
    }

    pub(crate) fn loaded_location_project(
        &self,
        address: &NavigationAddress,
        scope: AzureDevOpsAuthSelection,
    ) -> Result<Option<AzureDevOpsProjectId>> {
        if let NavigationAddress::Portal(PortalLocation::WorkItem {
            organization,
            project,
            ..
        }) = address
            && let Some(projects) = self
                .azure
                .azure_devops_projects
                .get(organization, scope)
                .as_loaded()
        {
            return project.matching_id(projects.iter().map(AsRef::as_ref));
        }
        Ok(None)
    }

    pub(crate) fn submit_location(
        &mut self,
        address: NavigationAddress,
        disposition: NavigationDisposition,
        draft: Option<(Id, String)>,
    ) {
        if let Some(pending) = PendingNavigation::new(self, address, disposition, draft) {
            self.favorites.navigation.insert(pending.tab, pending);
        }
    }

    pub(crate) fn submit_favorite(&mut self, id: FavoriteId, disposition: NavigationDisposition) {
        if let Some(favorite) = self.favorites.library.favorite(id) {
            self.submit_location(favorite.address.clone(), disposition, None);
            if let Some(pending) = self.favorites.navigation.get_mut(&self.tabs.active_id()) {
                pending.favorite = Some(id);
                if matches!(disposition, NavigationDisposition::Current)
                    && let Some(link) = self.favorites.returns.get(&pending.tab)
                    && link.browsing()
                    && link
                        .reason(&pending.address, self.egui_config.demo_mode)
                        .is_none()
                {
                    pending.prompt = Some(link.clone());
                }
            }
        }
    }

    pub(crate) fn submit_prompt_favorite(&mut self, id: FavoriteId, link: NotebookReturn) {
        if !link.live(self) {
            return;
        }
        self.submit_favorite(id, NavigationDisposition::Current);
        if let Some(pending) = self.favorites.navigation.get_mut(&self.tabs.active_id())
            && pending.favorite == Some(id)
        {
            pending.prompt = Some(link);
        }
    }

    pub(crate) fn show_pending_navigation(&mut self, ui: &Ui) {
        let tab = self.tabs.active_id();
        let Some(mut pending) = self.favorites.navigation.remove(&tab) else {
            return;
        };
        if !pending.valid(self, ui) {
            if pending.favorite.is_some() {
                self.favorites.error =
                    Some("The favorite or tab changed. Choose the destination again.".into());
            }
            return;
        }
        // A resolved CLI address can navigate immediately. Opening a modal even
        // for one frame would steal focus from a newly opened tab or its editor.
        if pending.error.is_none()
            && !pending.repair
            && !matches!(
                pending.address,
                NavigationAddress::Portal(_)
                    | NavigationAddress::Notebook { .. }
                    | NavigationAddress::Chat { .. }
            )
            && (pending.address.organization().is_none()
                || self
                    .azure_devops_organization_picker
                    .tracked_organizations
                    .as_loaded()
                    .is_some())
        {
            match NavigationVisit::new(&pending.address, None).and_then(|visit| {
                visit.check(self)?;
                Ok(visit)
            }) {
                Ok(visit) => {
                    pending.open(self, ui, visit);
                    return;
                }
                Err(error) => pending.error = Some(error.to_string()),
            }
        }
        let mut visit = None;
        let mut cancel = false;
        let response = Modal::new(Id::new(("open-native-location", tab))).show(ui.ctx(), |ui| {
            ui.set_max_width(560.);
            ui.heading("Open location");
            if let Ok(text) = pending.address.text() {
                ui.label(text);
            }
            if pending.error.is_none() {
                match pending.resolve(self, ui) {
                    Ok(resolved) => visit = resolved,
                    Err(error) => pending.error = Some(error.to_string()),
                }
            }
            if let Some(error) = &pending.error {
                ui.colored_label(ui.visuals().error_fg_color, error);
                if ui.button("Retry").clicked() {
                    pending.error = None;
                    pending.project = Loadable::NotLoaded;
                    pending.selected = None;
                    pending.id = Uuid::new_v4();
                }
                if pending.address.authentication().is_some()
                    && ui.button("Repair account").clicked()
                {
                    pending.repair = true;
                    pending.error = None;
                    pending.selected = None;
                }
            }
            ui.horizontal(|ui| {
                if ui.button("Accounts").clicked() {
                    self.open_background_tab(PortalTabTarget::Page(PortalPage::Accounts));
                }
                cancel = ui.button("Cancel").clicked();
            });
        });
        if cancel || response.should_close() {
            return;
        }
        if let Some(visit) = visit {
            pending.open(self, ui, visit);
        } else {
            self.favorites.navigation.insert(tab, pending);
        }
    }
}
