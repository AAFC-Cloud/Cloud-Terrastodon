use crate::app::MyApp;
use crate::azure_account_action::AzureAccountAction;
use crate::azure_account_operation::AzureAccountOperation;
use crate::azure_account_operation_event::AzureAccountOperationEvent;
use crate::azure_account_operation_origin::AzureAccountOperationOrigin;
use crate::azure_account_picker::AzureAccountPicker;
use crate::azure_account_picker_action::AzureAccountPickerAction;
use crate::azure_account_sign_in_method::AzureAccountSignInMethod;
use crate::capture_gui_failure::capture_gui_failure;
use crate::entra_directory_ui::loaded;
use crate::portal_navigation_drag::PortalNavigationDrag;
use crate::portal_page::PortalPage;
use crate::portal_tab_id::PortalTabId;
use crate::portal_tab_target::PortalTabTarget;
use cloud_terrastodon_auth::CloudTerrastodonAccountCatalogue;
use cloud_terrastodon_auth::CredentialAuthenticationProvider;
use cloud_terrastodon_auth_cli::AgentAccountSignIn;
use cloud_terrastodon_auth_types::AzureBearerAuthSource;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountId;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountNamespace;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountScope;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountSession;
use cloud_terrastodon_auth_types::CloudTerrastodonCredentialRegistration;
use cloud_terrastodon_auth_types::CloudTerrastodonCredentialSource;
use cloud_terrastodon_azure::AzureTenantId;
use cloud_terrastodon_command::app_work::Loadable;
use eframe::egui::CollapsingHeader;
use eframe::egui::Context;
use eframe::egui::Ui;
use std::sync::Arc;
use teamy_cancellation::CancellationError;
use teamy_tracing::DiagnosticReport;
use teamy_tracing::gui::DiagnosticReportView;

/// This shortcut opens the account details. Signing in still requires its own action.
pub(crate) fn sign_in_again_button(ui: &mut Ui) -> bool {
    let response = ui.button("Sign in again");
    PortalNavigationDrag::page(&response, PortalPage::Accounts, |drag| {
        drag.after_open(|app, tab| {
            if let Some(selection) = app
                .azure_content_for_tab(tab)
                .and_then(|content| app.ready_azure_authentication_for(content.authentication))
            {
                app.show_account_sign_in_details(selection, true);
            }
        });
    });
    response.clicked()
}

impl MyApp {
    pub(crate) fn apply_demo_inventory(&mut self, catalogue: CloudTerrastodonAccountCatalogue) {
        self.account_picker.clear_selection_state();
        self.account_sign_in_failure = None;
        self.account_manager
            .set_account_scope(self.executor.account_scope().is_some());
        self.tenant_manager.reset_catalogue();

        self.apply_account_catalogue(Ok(catalogue), false);
    }

    pub(crate) fn demo_allows_tenant(&self, tenant: AzureTenantId) -> bool {
        self.executor
            .account_scope()
            .is_none_or(|scope| scope.tenant_id() == Some(tenant))
    }

    pub(crate) fn demo_allows_account(&self, account: CloudTerrastodonAccountId) -> bool {
        self.executor
            .account_scope()
            .is_none_or(|scope| scope.account_id() == account)
    }

    pub(crate) fn handle_account_picker_action(
        &mut self,
        action: AzureAccountPickerAction,
        ctx: &Context,
    ) {
        match action {
            AzureAccountPickerAction::Select(selection) => {
                self.select_account(self.tabs.active_id(), selection);
            }
            AzureAccountPickerAction::SignIn(selection) => {
                self.start_account_operation(
                    AzureAccountAction::sign_in(
                        selection.account_id,
                        AzureAccountPicker::selected_source(selection),
                    ),
                    Some(selection),
                    ctx,
                );
            }
            AzureAccountPickerAction::SignInWithDeviceCode(account_id) => {
                let selection = self
                    .account_picker
                    .catalogue
                    .as_ref()
                    .ok()
                    .and_then(|catalogue| catalogue.by_id(account_id).ok())
                    .and_then(|account| match account.namespace {
                        CloudTerrastodonAccountNamespace::Entra { tenant_id } => {
                            Some(AzureBearerAuthenticationSelection {
                                account_id,
                                tenant_id,
                                auth_source: AzureBearerAuthSource::AzureCli,
                            })
                        }
                        _ => None,
                    });
                self.start_account_operation(
                    AzureAccountAction::Login {
                        account_id,
                        method: AzureAccountSignInMethod::AzureCliDeviceCode,
                    },
                    selection,
                    ctx,
                );
            }
            AzureAccountPickerAction::Reload => {
                self.start_account_operation(AzureAccountAction::Reload, None, ctx);
            }
            AzureAccountPickerAction::ManageAccounts => {
                self.tabs
                    .open_kept(PortalTabTarget::Page(PortalPage::Accounts));
                self.sync_azure_content();
            }
        }
    }

    fn select_account(&mut self, tab: PortalTabId, selection: AzureBearerAuthenticationSelection) {
        if !self.demo_allows_account(selection.account_id)
            || !self.demo_allows_tenant(selection.tenant_id)
        {
            return;
        }
        let Some(content) = self.azure_content_for_tab_mut(tab) else {
            return;
        };
        let changed = content.authentication != Some(selection);
        content.authentication = Some(selection);
        self.account_picker.set_selection_error(tab, None);
        if self.executor.account_scope().is_none() {
            self.egui_config.azure_authentication = Some(selection);
        }
        if changed {
            self.reset_azure_content_for_tab(tab);
        }
    }

    pub(crate) fn ready_azure_authentication(&self) -> Option<AzureBearerAuthenticationSelection> {
        self.ready_azure_authentication_for(self.azure.authentication)
    }

    pub(crate) fn ready_azure_authentication_for(
        &self,
        selection: Option<AzureBearerAuthenticationSelection>,
    ) -> Option<AzureBearerAuthenticationSelection> {
        if self.account_operation.is_some() {
            return None;
        }
        let selection = selection?;
        let registration =
            selected_registration(self.account_picker.catalogue.as_ref().ok()?, selection)?;
        matches!(
            registration.session,
            CloudTerrastodonAccountSession::Active { .. }
        )
        .then_some(selection)
    }

    pub(crate) fn show_azure_authentication_required(&mut self, ui: &mut Ui) -> bool {
        if self.ready_azure_authentication().is_some() {
            return false;
        }
        if self.account_operation.is_some() {
            ui.spinner();
        } else if let Some(selection) = self.azure.authentication
            && self
                .account_picker
                .catalogue
                .as_ref()
                .ok()
                .and_then(|catalogue| selected_registration(catalogue, selection))
                .is_some()
        {
            if ui.button("Sign in").clicked() {
                self.handle_account_picker_action(
                    AzureAccountPickerAction::SignIn(selection),
                    ui.ctx(),
                );
            }
        } else if ui.button("Choose account").clicked() {
            self.account_picker.open(self.tabs.active_id());
            ui.ctx().request_repaint();
        }
        true
    }

    pub(crate) fn open_selected_account_sign_in(&mut self) {
        if let Some(selection) = self.ready_azure_authentication() {
            self.account_manager.open_reauthentication(
                selection.account_id,
                AzureAccountPicker::selected_source(selection),
            );
            self.tabs
                .open_kept(PortalTabTarget::Page(PortalPage::Accounts));
            self.sync_azure_content();
        }
    }

    pub(crate) fn open_account_sign_in_page(
        &mut self,
        selection: AzureBearerAuthenticationSelection,
        reauthenticate: bool,
        background: bool,
    ) {
        if !self.show_account_sign_in_details(selection, reauthenticate) {
            return;
        }
        let target = PortalTabTarget::Page(PortalPage::Accounts);
        if background {
            self.open_background_tab_with(target, |_, _| {});
        } else {
            self.tabs.open_kept(target);
            self.sync_azure_content();
        }
    }

    pub(crate) fn show_account_sign_in_details(
        &mut self,
        selection: AzureBearerAuthenticationSelection,
        reauthenticate: bool,
    ) -> bool {
        if !self.demo_allows_account(selection.account_id)
            || !self.demo_allows_tenant(selection.tenant_id)
        {
            return false;
        }
        if reauthenticate {
            self.account_manager.open_reauthentication(
                selection.account_id,
                AzureAccountPicker::selected_source(selection),
            );
        } else {
            self.account_manager.open_account(selection.account_id);
        }
        true
    }

    pub(crate) fn start_agent_account_sign_in(
        &mut self,
        sign_in: AgentAccountSignIn,
        ctx: &Context,
    ) -> Result<(), &'static str> {
        self.start_handoff_account_sign_in(
            sign_in,
            ctx,
            "The reviewed sign-in is unavailable. Reload the account list and try again.",
            "The account already has a session for this source. Use --reauthenticate to replace it.",
            "Could not start sign-in. Ask the user to check the sign-in dialog.",
        )
    }

    pub(crate) fn start_notebook_account_sign_in(
        &mut self,
        sign_in: AgentAccountSignIn,
        ctx: &Context,
    ) -> Result<(), &'static str> {
        self.start_handoff_account_sign_in(
            sign_in,
            ctx,
            "This account credential is no longer available. Reload accounts and try again.",
            "This account already has an active session for this source. Use --reauthenticate or open the account page to sign in again.",
            "Could not start sign-in.",
        )
    }

    fn start_handoff_account_sign_in(
        &mut self,
        sign_in: AgentAccountSignIn,
        ctx: &Context,
        unavailable_message: &'static str,
        active_session_message: &'static str,
        launch_failure_message: &'static str,
    ) -> Result<(), &'static str> {
        if self.account_operation.is_some() {
            return Err("Another account operation is running. Wait for it to finish.");
        }
        let selection = sign_in.authentication();
        if !self.demo_allows_account(selection.account_id)
            || !self.demo_allows_tenant(selection.tenant_id)
        {
            return Err("This account sign-in is outside the current demo scope.");
        }
        let registration = self
            .account_picker
            .catalogue
            .as_ref()
            .ok()
            .and_then(|catalogue| selected_registration(catalogue, selection))
            .ok_or(unavailable_message)?;
        if !sign_in.reauthenticate
            && matches!(
                registration.session,
                CloudTerrastodonAccountSession::Active { .. }
            )
        {
            return Err(active_session_message);
        }
        let method = if sign_in.uses_device_code() {
            AzureAccountSignInMethod::AzureCliDeviceCode
        } else {
            AzureAccountSignInMethod::RegisteredSource(AzureAccountPicker::selected_source(
                selection,
            ))
        };
        let account_id = selection.account_id;
        let action = if sign_in.reauthenticate {
            AzureAccountAction::Reauthenticate { account_id, method }
        } else {
            AzureAccountAction::Login { account_id, method }
        };
        self.start_account_operation(action, None, ctx)
            .then_some(())
            .ok_or(launch_failure_message)
    }

    fn start_account_operation(
        &mut self,
        action: AzureAccountAction,
        picker_selection: Option<AzureBearerAuthenticationSelection>,
        ctx: &Context,
    ) -> bool {
        if self.account_operation.is_some() {
            return false;
        }
        let signing_in = action.login_target().is_some();
        if signing_in {
            self.account_sign_in_failure = None;
        }
        let tab = self.tabs.active_id();
        let origin = AzureAccountOperationOrigin {
            tab,
            generation: self.azure.account_generation,
            picker_selection,
        };
        match AzureAccountOperation::start(
            action,
            origin,
            self.account_store.clone(),
            self.account_authentication.clone(),
            &self.executor,
            &self.work_cache,
            &self.work_tracker,
            ctx,
        ) {
            Ok(operation) => {
                self.account_picker.set_selection_error(tab, None);
                self.account_operation = Some(operation);
                true
            }
            Err(error) => {
                self.show_account_error(
                    tab,
                    signing_in,
                    capture_gui_failure(error, "Could not start account operation"),
                );
                false
            }
        }
    }

    pub(crate) fn show_accounts_page(&mut self, ui: &mut Ui) {
        let busy = self.account_operation.is_some();
        let needs_helix_servers = self
            .account_picker
            .catalogue
            .as_ref()
            .is_ok_and(|catalogue| self.account_manager.needs_helix_servers(catalogue));
        if needs_helix_servers {
            if matches!(self.helix.servers, Loadable::NotLoaded) {
                self.refresh_helix_catalogue();
            }
            self.helix.show_catalogue_error(ui);
        }
        self.tenant_manager.load_catalogue_if_needed(
            &self.work_tracker,
            &self.executor,
            &self.work_cache,
            ui.ctx(),
        );
        let mut open_tenants = false;
        let helix_servers = if needs_helix_servers {
            loaded(
                ui,
                &self.helix.servers,
                "Could not read saved Helix servers.",
            )
        } else {
            None
        };
        if let Some(action) = self.account_manager.show(
            ui,
            self.account_picker.catalogue.as_ref().ok(),
            helix_servers,
            busy,
            self.tenant_manager.tracked_tenants(),
            &mut open_tenants,
        ) {
            self.start_account_operation(action, None, ui.ctx());
        }
        if open_tenants {
            self.tabs
                .open_kept(PortalTabTarget::Page(PortalPage::AzureTenants));
            self.sync_azure_content();
        }
    }

    pub(crate) fn show_account_operation(&mut self, ctx: &Context) {
        if let Some(operation) = &self.account_operation {
            operation.show(ctx, self.account_picker.catalogue.as_ref().ok());
        } else if let Some(error) = &self.account_sign_in_failure
            && AzureAccountOperation::show_sign_in_failure(ctx, error)
        {
            self.account_sign_in_failure = None;
        }
    }

    pub(crate) fn show_azure_tenants_page(&mut self, ui: &mut Ui, tenant: Option<AzureTenantId>) {
        if tenant.is_some_and(|tenant| !self.demo_allows_tenant(tenant)) {
            ui.label("This tenant is unavailable in demo mode.");
            return;
        }
        if self.account_operation.is_some() {
            ui.spinner();
            return;
        }
        if let Some(error) = self.account_picker.selection_error(self.tabs.active_id()) {
            CollapsingHeader::new("Account operation failed")
                .id_salt(("tenant-account-operation-error", tenant))
                .show(ui, |ui| DiagnosticReportView::new(error).show(ui));
        }
        let accounts = match &self.account_picker.catalogue {
            Ok(catalogue) => Some(catalogue),
            Err(error) => {
                CollapsingHeader::new("Could not read registered accounts")
                    .id_salt(("tenant-account-catalogue-error", tenant))
                    .show(ui, |ui| DiagnosticReportView::new(error).show(ui));
                None
            }
        };
        if let Some(tenant) = tenant {
            if let Some(action) = self.tenant_manager.show_tenant(
                ui,
                tenant,
                &self.work_tracker,
                &self.executor,
                &self.work_cache,
                self.azure.authentication,
                accounts,
            ) {
                self.start_account_operation(action, None, ui.ctx());
            }
        } else if let Some(open) = self.tenant_manager.show_list(
            ui,
            &self.work_tracker,
            &self.executor,
            &self.work_cache,
            accounts,
        ) {
            open.apply(self);
        }
    }

    pub(crate) fn poll_account_operation(&mut self) {
        let Some(AzureAccountOperationEvent::Finished {
            outcome,
            catalogue,
            provider_closed,
        }) = self
            .account_operation
            .as_mut()
            .and_then(AzureAccountOperation::poll)
        else {
            return;
        };
        let Some(operation) = self.account_operation.take() else {
            return;
        };
        let origin = operation.origin;
        // Catalogue refresh resets inventory generations. Verify the originating
        // view before that reset so a late sign-in can't retarget another view.
        let picker_selection = self
            .azure_content_for_tab_mut(origin.tab)
            .filter(|content| content.account_generation == origin.generation)
            .and(origin.picker_selection);
        self.apply_account_catalogue(catalogue, provider_closed);
        match outcome {
            Ok(Some(new_account))
                if self
                    .tabs
                    .tab(origin.tab)
                    .is_some_and(|tab| tab.target().page() == PortalPage::Accounts) =>
            {
                self.account_manager.open_newly_added_account(new_account);
            }
            Ok(Some(_)) => {}
            Ok(None) => {
                if let Some(selection) = picker_selection
                    && let Ok(catalogue) = &self.account_picker.catalogue
                    && selected_registration(catalogue, selection).is_some_and(|registration| {
                        matches!(
                            registration.session,
                            CloudTerrastodonAccountSession::Active { .. }
                        )
                    })
                {
                    self.select_account(origin.tab, selection);
                }
            }
            // Cleanup failures wrap the original cancellation and still need to
            // be shown. Only a bare cancellation is a normal dismissal.
            Err(error)
                if error
                    .report
                    .chain()
                    .next()
                    .is_some_and(|cause| cause.is::<CancellationError>()) => {}
            Err(error) => {
                self.show_account_error(origin.tab, operation.login_target.is_some(), error)
            }
        }
    }

    fn show_account_error(
        &mut self,
        origin: PortalTabId,
        signing_in: bool,
        report: DiagnosticReport,
    ) {
        // A sign-in prompt belongs to the app, which may display a different
        // tab by the time the external authentication flow finishes.
        if signing_in {
            self.account_sign_in_failure = Some(report);
            return;
        }
        match self.tabs.tab(origin).map(|tab| tab.target().page()) {
            Some(PortalPage::Accounts) => self.account_manager.show_error(report),
            Some(PortalPage::AzureTenants) => {
                self.account_picker
                    .set_selection_error(origin, Some(report));
            }
            Some(_) => {
                self.account_picker
                    .set_selection_error(origin, Some(report));
                self.account_picker.open(origin);
            }
            None => {}
        }
    }

    fn apply_account_catalogue(
        &mut self,
        mut catalogue: Result<CloudTerrastodonAccountCatalogue, DiagnosticReport>,
        provider_closed: bool,
    ) {
        let restricted = self.executor.account_scope().is_some();
        if let (Some(scope), Ok(catalogue)) = (self.executor.account_scope(), &mut catalogue) {
            let profile = catalogue
                .by_id(scope.account_id())
                .ok()
                .filter(|profile| &profile.namespace == scope.namespace());
            if let Some(profile) = profile {
                let refreshed = CloudTerrastodonAccountScope::from(profile);
                catalogue.retain_account(scope.account_id());
                if &refreshed != scope {
                    self.executor = self.executor.with_account_scope(refreshed);
                }
            } else {
                *catalogue = CloudTerrastodonAccountCatalogue::default();
            }
        }
        self.helix.invalidate_accounts();
        // Wait for the previous provider's leases before admitting any work
        // against the new catalogue. Workers hold only the provider they used.
        if provider_closed {
            let authentication = Arc::new(CredentialAuthenticationProvider::from_store(
                self.account_store.clone(),
            ));
            match self.executor.with_authentication(authentication.clone()) {
                Ok(executor) => {
                    self.executor = executor;
                    self.account_authentication = Arc::clone(&authentication);
                    self.account_authentication_updates
                        .send_replace(authentication);
                }
                Err(error) => {
                    self.account_picker.catalogue = Err(capture_gui_failure(
                        error,
                        "Could not install updated account authentication",
                    ));
                    self.account_profiles = Default::default();
                    self.invalidate_azure_accounts(|_| true);
                    return;
                }
            }
        }
        let previous = self.account_picker.catalogue.as_ref().ok().cloned();
        self.invalidate_azure_accounts(|content| {
            let (Some(previous), Ok(current)) = (&previous, &catalogue) else {
                return true;
            };
            // Requests not admitted by the retired provider must start again.
            (provider_closed && content.is_loading())
                || content.authentication.is_some_and(|selection| {
                    selected_registration(previous, selection)
                        != selected_registration(current, selection)
                })
                || content
                    .devops_pat_accounts
                    .values()
                    .any(|&id| pat_registration(previous, id) != pat_registration(current, id))
        });
        if let Ok(catalogue) = &catalogue {
            let missing = |selection| selected_registration(catalogue, selection).is_none();
            if !restricted && self.egui_config.azure_authentication.is_some_and(missing) {
                self.egui_config.azure_authentication = None;
            }
            let tabs: Vec<_> = self.tabs.iter().map(|(_, tab, _)| tab.id).collect();
            for tab in tabs {
                if let Some(content) = self.azure_content_for_tab_mut(tab)
                    && content.authentication.is_some_and(missing)
                {
                    content.authentication = None;
                }
            }
        }
        self.account_picker.catalogue = catalogue;
        self.account_profiles = Default::default();
    }
}

fn pat_registration(
    catalogue: &CloudTerrastodonAccountCatalogue,
    account_id: CloudTerrastodonAccountId,
) -> Option<&CloudTerrastodonCredentialRegistration> {
    catalogue
        .by_id(account_id)
        .ok()?
        .registration(CloudTerrastodonCredentialSource::PersonalAccessToken)
        .ok()
}

fn selected_registration(
    catalogue: &CloudTerrastodonAccountCatalogue,
    selection: AzureBearerAuthenticationSelection,
) -> Option<&CloudTerrastodonCredentialRegistration> {
    let account = catalogue.by_id(selection.account_id).ok()?;
    if account.namespace
        != (CloudTerrastodonAccountNamespace::Entra {
            tenant_id: selection.tenant_id,
        })
    {
        return None;
    }
    account
        .registration(AzureAccountPicker::selected_source(selection))
        .ok()
}
