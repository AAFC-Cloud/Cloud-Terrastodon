use crate::app::MyApp;
use crate::portal_tab_id::PortalTabId;
use crate::portal_tab_target::PortalTabTarget;
use cloud_terrastodon_auth_types::AuthSource;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountNamespace;
use cloud_terrastodon_azure::AzureTenantId;
use cloud_terrastodon_azure::SubscriptionName;
use eframe::egui::PointerButton;
use eframe::egui::Response;

/// Open a destination using the current tab policy or in a separate background tab.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum PortalTabOpen {
    Current(PortalTabTarget),
    Background(PortalTabTarget),
    /// A reflected Azure link can identify the tenant and seed a client-side search.
    AzureLink {
        target: PortalTabTarget,
        background: bool,
        tenant_id: Option<AzureTenantId>,
        subscription_search: Option<SubscriptionName>,
    },
    /// A directory result can retain the account under which its objects were selected.
    DirectoryLink {
        target: PortalTabTarget,
        background: bool,
        account: AzureBearerAuthenticationSelection,
    },
}

impl PortalTabOpen {
    pub fn with_directory_account(
        self,
        account: Option<AzureBearerAuthenticationSelection>,
    ) -> Self {
        let Some(account) = account else {
            return self;
        };
        match self {
            Self::Current(target)
                if matches!(
                    target,
                    PortalTabTarget::EntraGroup(_)
                        | PortalTabTarget::EntraUser(_)
                        | PortalTabTarget::EntraServicePrincipal(_)
                ) =>
            {
                Self::DirectoryLink {
                    target,
                    background: false,
                    account,
                }
            }
            Self::Background(target)
                if matches!(
                    target,
                    PortalTabTarget::EntraGroup(_)
                        | PortalTabTarget::EntraUser(_)
                        | PortalTabTarget::EntraServicePrincipal(_)
                ) =>
            {
                Self::DirectoryLink {
                    target,
                    background: true,
                    account,
                }
            }
            unscoped => unscoped,
        }
    }

    pub fn in_background(self) -> Self {
        match self {
            Self::Current(target) => Self::Background(target),
            Self::AzureLink {
                target,
                tenant_id,
                subscription_search,
                ..
            } => Self::AzureLink {
                target,
                background: true,
                tenant_id,
                subscription_search,
            },
            Self::DirectoryLink {
                target, account, ..
            } => Self::DirectoryLink {
                target,
                background: true,
                account,
            },
            Self::Background(_) => self,
        }
    }

    pub fn opens_in_background(response: &Response) -> bool {
        response.middle_clicked()
            || (response.clicked_by(PointerButton::Primary)
                && response
                    .ctx
                    .input(|input| input.modifiers.ctrl || input.modifiers.command))
    }

    pub fn from_response(
        response: &Response,
        target: impl FnOnce() -> PortalTabTarget,
    ) -> Option<Self> {
        if Self::opens_in_background(response) {
            Some(Self::Background(target()))
        } else if response.clicked() {
            Some(Self::Current(target()))
        } else {
            None
        }
    }

    /// Apply the navigation and report whether the current view should stop drawing.
    pub fn apply(self, app: &mut MyApp) -> bool {
        let background = matches!(
            &self,
            Self::Background(_)
                | Self::AzureLink {
                    background: true,
                    ..
                }
                | Self::DirectoryLink {
                    background: true,
                    ..
                }
        );
        self.open_with(app, |_, _| {}) && !background
    }

    pub fn open_with(
        self,
        app: &mut MyApp,
        after_open: impl FnOnce(&mut MyApp, PortalTabId) + 'static,
    ) -> bool {
        match self {
            Self::Current(target) => app.navigate_tab_with(target, after_open),
            Self::Background(target) => {
                app.open_background_tab_with(target, after_open);
                true
            }
            Self::DirectoryLink {
                target,
                background,
                account,
            } => {
                let seed_tab = move |app: &mut MyApp, tab| {
                    if app.demo_allows_account(account.account_id)
                        && app.demo_allows_tenant(account.tenant_id)
                    {
                        Self::seed_authentication(app, tab, Some(account));
                    }
                    after_open(app, tab);
                };
                if background {
                    app.open_background_tab_with(target, seed_tab);
                    true
                } else {
                    app.navigate_tab_with(target, seed_tab)
                }
            }
            Self::AzureLink {
                target,
                background,
                tenant_id,
                subscription_search,
            } => {
                let seed_tab = move |app: &mut MyApp, tab| {
                    if let Some(tenant_id) = tenant_id {
                        Self::seed_tenant(app, tab, tenant_id);
                    }
                    if let Some(name) = subscription_search
                        && let Some(content) = app.azure_content_for_tab_mut(tab)
                    {
                        content.resource_search = name.to_string();
                    }
                    after_open(app, tab);
                };
                if background {
                    app.open_background_tab_with(target, seed_tab);
                    true
                } else {
                    app.navigate_tab_with(target, seed_tab)
                }
            }
        }
    }

    fn seed_tenant(app: &mut MyApp, tab: PortalTabId, tenant_id: AzureTenantId) {
        if app
            .azure_content_for_tab(tab)
            .and_then(|content| content.authentication)
            .is_some_and(|selection| selection.tenant_id == tenant_id)
        {
            return;
        }
        let selection = app
            .account_picker
            .catalogue
            .as_ref()
            .ok()
            .and_then(|catalogue| {
                catalogue
                    .resolve(
                        None,
                        Some(&CloudTerrastodonAccountNamespace::Entra { tenant_id }),
                    )
                    .ok()
            })
            .and_then(|profile| profile.azure_bearer_selection(AuthSource::Auto).ok());
        Self::seed_authentication(app, tab, selection);
    }

    fn seed_authentication(
        app: &mut MyApp,
        tab: PortalTabId,
        selection: Option<AzureBearerAuthenticationSelection>,
    ) {
        if let Some(content) = app.azure_content_for_tab_mut(tab)
            && content.authentication != selection
        {
            content.authentication = selection;
            app.account_picker.set_selection_error(tab, None);
            app.reset_azure_content_for_tab(tab);
        }
    }
}
