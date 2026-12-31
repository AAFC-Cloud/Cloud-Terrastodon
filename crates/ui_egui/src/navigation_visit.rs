use crate::app::MyApp;
use crate::azure_devops_organization_picker::AzureDevOpsOrganizationPicker;
use crate::portal_tab_id::PortalTabId;
use crate::portal_tab_open::PortalTabOpen;
use crate::portal_tab_target::PortalTabTarget;
use cloud_terrastodon_auth_types::AzureDevOpsAuthSelection;
use cloud_terrastodon_shell::NavigationAddress;
use cloud_terrastodon_shell::PortalLocation;
use eyre::Result;
use eyre::ensure;

/// Scope attached to one committed tab visit, independent of the favorites library.
#[derive(Clone)]
pub(crate) struct NavigationVisit {
    pub target: PortalTabTarget,
    pub authentication: Option<AzureDevOpsAuthSelection>,
    pub origin: Option<PortalLocation>,
}

impl NavigationVisit {
    pub fn new(address: &NavigationAddress, origin: Option<PortalLocation>) -> Result<Self> {
        Ok(Self {
            target: PortalTabTarget::from_navigation_address(address)?,
            authentication: address.authentication(),
            origin,
        })
    }

    pub fn check(&self, app: &MyApp) -> Result<()> {
        if let Some(organization) = self.target.devops_organization() {
            ensure!(
                organization.collection_name().is_none()
                    || app
                        .azure_devops_organization_picker
                        .tracked_organization(organization)
                        .is_some(),
                "Track this exact DevOps Server collection before opening a link"
            );
        }
        match self.authentication {
            Some(AzureDevOpsAuthSelection::Bearer(bearer)) => {
                ensure!(
                    app.demo_allows_account(bearer.account_id)
                        && app.demo_allows_tenant(bearer.tenant_id)
                        && app.ready_azure_authentication_for(Some(bearer)) == Some(bearer),
                    "The saved account, tenant or authentication source is unavailable"
                );
                if let Some(organization) = self.target.devops_organization() {
                    ensure!(
                        app.azure_devops_organization_picker
                            .tracked_tenant(organization)
                            .is_none_or(|tenant| tenant == bearer.tenant_id),
                        "The account does not belong to the organization's tenant"
                    );
                }
                if let PortalTabTarget::EntraGroupSelection {
                    authentication,
                    group_ids,
                } = &self.target
                {
                    ensure!(
                        *authentication == bearer && !group_ids.is_empty(),
                        "This group selection has inconsistent scope"
                    );
                }
            }
            Some(AzureDevOpsAuthSelection::PersonalAccessToken { account_id }) => {
                ensure!(
                    app.demo_allows_account(account_id)
                        && app.account_operation.is_none()
                        && self.target.devops_organization().is_some_and(|org| app
                            .account_picker
                            .catalogue
                            .as_ref()
                            .ok()
                            .and_then(|catalogue| catalogue.by_id(account_id).ok())
                            .is_some_and(|profile| AzureDevOpsOrganizationPicker::has_active_pat(
                                profile, org
                            ))),
                    "The saved PAT account is unavailable for this organization"
                );
            }
            None => {}
        }
        Ok(())
    }

    pub fn seed(&self, app: &mut MyApp, tab: PortalTabId) {
        let Some(position) = app.tabs.tab(tab).map(|tab| tab.history_position()) else {
            return;
        };
        let Some(content) = app.azure_content_for_tab_mut(tab) else {
            return;
        };
        let mut changed = false;
        match self.authentication {
            Some(AzureDevOpsAuthSelection::Bearer(bearer)) => {
                changed = content.authentication.replace(bearer) != Some(bearer);
                if let Some(org) = self.target.devops_organization() {
                    changed |= content.devops_pat_accounts.remove(org).is_some();
                }
            }
            Some(AzureDevOpsAuthSelection::PersonalAccessToken { account_id }) => {
                if let Some(org) = self.target.devops_organization() {
                    changed = content.devops_pat_accounts.insert(org.clone(), account_id)
                        != Some(account_id);
                }
            }
            None => {}
        }
        content.navigation_visits.insert(position, self.clone());
        if changed {
            app.account_picker.set_selection_error(tab, None);
            app.reset_azure_content_for_tab(tab);
        }
        app.portal_addresses.remove(&tab);
    }

    pub fn open(
        self,
        app: &mut MyApp,
        open: PortalTabOpen,
        still_valid: impl FnOnce(&MyApp) -> bool + 'static,
        after_open: impl FnOnce(&mut MyApp, PortalTabId) + 'static,
    ) -> bool {
        if let Err(error) = self.check(app) {
            app.favorites.error = Some(error.to_string());
            return false;
        }
        let separate = matches!(&open, PortalTabOpen::Current(_))
            && app.tabs.active() == &self.target
            && self.authentication.is_some()
            && app.navigation_scope_for(app.tabs.active_id(), &self.target) != self.authentication;
        let target = self.target.clone();
        let guard = self.clone();
        let configure = move |app: &mut MyApp, tab| {
            self.seed(app, tab);
            after_open(app, tab);
        };
        if separate {
            app.open_pane_tab_with(target, app.tabs.active_pane(), None, configure);
            true
        } else if matches!(open, PortalTabOpen::Current(_))
            && app.tabs.active() != &target
            && app
                .tabs
                .tab(app.tabs.active_id())
                .is_some_and(|tab| tab.preview)
        {
            let previous = app.tabs.active_id();
            let epoch = app.demo_workspace_epoch;
            let generation = app.tabs.tab(previous).map(|tab| tab.meta.generation);
            app.confirm_work_item_leave([previous], move |app| {
                if epoch != app.demo_workspace_epoch
                    || generation != app.tabs.tab(previous).map(|tab| tab.meta.generation)
                {
                    return;
                }
                if !still_valid(app) {
                    app.favorites.error =
                        Some("The location or account changed. Open the location again.".into());
                } else if let Err(error) = guard.check(app) {
                    app.favorites.error = Some(error.to_string());
                } else if app.select_tab_for_navigation(previous) {
                    app.navigate_tab_now(target, configure);
                }
            })
        } else {
            open.open_with(app, configure)
        }
    }
}

impl MyApp {
    pub(crate) fn navigation_scope_for(
        &self,
        tab: PortalTabId,
        target: &PortalTabTarget,
    ) -> Option<AzureDevOpsAuthSelection> {
        let content = self.azure_content_for_tab(tab)?;
        if let Some(organization) = target.devops_organization() {
            return content
                .devops_pat_accounts
                .get(organization)
                .copied()
                .map(|account_id| AzureDevOpsAuthSelection::PersonalAccessToken { account_id })
                .or_else(|| content.authentication.map(Into::into));
        }
        if let PortalTabTarget::EntraGroupSelection { authentication, .. } = target {
            return Some((*authentication).into());
        }
        content.authentication.map(Into::into)
    }

    pub(crate) fn current_navigation_address(&self) -> Option<NavigationAddress> {
        let target = self.tabs.active();
        let bearer = self.ready_azure_authentication();
        let devops = target
            .devops_organization()
            .and_then(|org| self.ready_azure_devops_authentication_for(org));
        target.navigation_address(bearer, devops)
    }

    pub(crate) fn navigation_visit(&self, tab: PortalTabId) -> Option<&NavigationVisit> {
        let page = self.tabs.tab(tab)?;
        self.azure_content_for_tab(tab)?
            .navigation_visits
            .get(&page.history_position())
            .filter(|visit| &visit.target == page.target())
    }

    pub(crate) fn record_navigation_scope(&mut self, tab: PortalTabId, target: &PortalTabTarget) {
        let Some(page) = self.tabs.tab(tab) else {
            return;
        };
        let (targets, index) = page.history();
        let position = page.history_position();
        let first = position - index;
        let end = first + targets.len();
        let authentication = self.navigation_scope_for(tab, target);
        let Some(content) = self.azure_content_for_tab_mut(tab) else {
            return;
        };
        content
            .navigation_visits
            .retain(|i, _| (first..end).contains(i));
        let origin = content
            .navigation_visits
            .get(&position)
            .filter(|visit| &visit.target == target)
            .and_then(|visit| visit.origin.clone());
        content.navigation_visits.insert(
            position,
            NavigationVisit {
                target: target.clone(),
                authentication,
                origin,
            },
        );
    }

    pub(crate) fn restore_navigation_scope(&mut self) {
        let tab = self.tabs.active_id();
        if let Some(visit) = self.navigation_visit(tab).cloned() {
            visit.seed(self, tab);
        }
    }
}
