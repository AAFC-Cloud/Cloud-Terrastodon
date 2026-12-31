use crate::app::MyApp;
use crate::cloud_reflected_table_semantics::CloudReflectedTableSemantics;
use crate::portal_navigation_drag::PortalNavigationDrag;
use crate::portal_navigation_preferences::PortalNavigationPreferences;
use crate::portal_split_side::PortalSplitSide;
use crate::portal_tab_id::PortalTabId;
use crate::portal_tab_menu::menu_item;
use crate::portal_tab_target::PortalTabTarget;
use cloud_terrastodon_auth_types::AuthSource;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountNamespace;
use cloud_terrastodon_azure::AzureTenantId;
use cloud_terrastodon_azure::SubscriptionName;
use cloud_terrastodon_ui_shell::reflected_table_link::ReflectedTableLink;
use cloud_terrastodon_ui_shell::shell_tab_open::ShellTabOpen;
use eframe::egui::Id;
use eframe::egui::PointerButton;
use eframe::egui::Response;
use eframe::egui::Ui;

/// Open a destination using the current tab policy, in a background tab, or in a split pane.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PortalTabOpen {
    Current(PortalTabTarget),
    Background(PortalTabTarget),
    Split {
        target: PortalTabTarget,
        side: PortalSplitSide,
    },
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
    pub(crate) fn from_shell(open: ShellTabOpen<PortalTabTarget>) -> Self {
        match open {
            ShellTabOpen::Current(target) => Self::Current(target),
            ShellTabOpen::Background(target) => Self::Background(target),
            ShellTabOpen::Split { target, side } => Self::Split { target, side },
        }
    }

    pub fn target(&self) -> &PortalTabTarget {
        match self {
            Self::Current(target)
            | Self::Background(target)
            | Self::Split { target, .. }
            | Self::AzureLink { target, .. }
            | Self::DirectoryLink { target, .. } => target,
        }
    }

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
            Self::Background(_) | Self::Split { .. } => self,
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
        Self::from_link_response(response, || Some(Self::Current(target())))
    }

    /// Use the same destination for a primary click, background open or drag.
    /// Starting a drag doesn't navigate or run the caller's click action.
    pub fn from_link_response(
        response: &Response,
        link: impl FnOnce() -> Option<Self>,
    ) -> Option<Self> {
        Self::from_link_with_drag(response, link, |_| {})
    }

    pub fn from_link_with_drag(
        response: &Response,
        link: impl FnOnce() -> Option<Self>,
        configure: impl FnOnce(&mut PortalNavigationDrag),
    ) -> Option<Self> {
        if Self::opens_in_background(response) {
            link().map(Self::in_background)
        } else if response.clicked() {
            link()
        } else {
            PortalNavigationDrag::register(response, link, configure);
            None
        }
    }

    /// Handle drag, click, middle/Ctrl-click, and a right-click split menu for a navigation item.
    pub fn from_navigation_response(
        response: &Response,
        target: impl FnOnce() -> PortalTabTarget,
    ) -> Option<Self> {
        Self::from_navigation_item(response, target, |_| {})
    }

    pub fn from_navigation_item(
        response: &Response,
        target: impl FnOnce() -> PortalTabTarget,
        configure: impl FnOnce(&mut PortalNavigationDrag),
    ) -> Option<Self> {
        let mut build = Some(target);
        let mut action = None;
        response.context_menu(|ui| {
            let Some(build) = build.take() else { return };
            let target = build();
            if menu_item(ui, "Open in new tab", None) {
                action = Some(Self::Background(target.clone()));
            }
            ui.separator();
            for (label, side) in [
                ("Split right", PortalSplitSide::Right),
                ("Split down", PortalSplitSide::Bottom),
            ] {
                if menu_item(ui, label, None) {
                    action = Some(Self::Split {
                        target: target.clone(),
                        side,
                    });
                }
            }
            Self::Current(target).favorite_menu(ui);
            ui.separator();
            PortalNavigationPreferences::split_menu(ui);
        });
        action.or_else(|| {
            Self::from_link_with_drag(
                response,
                || build.map(|target| Self::Current(target())),
                configure,
            )
        })
    }

    pub(crate) fn favorite_menu(&self, ui: &mut Ui) {
        if self.target().can_favorite()
            && !matches!(
                self,
                Self::AzureLink {
                    subscription_search: Some(_),
                    ..
                }
            )
            && menu_item(ui, "Add to favorites", None)
        {
            ui.data_mut(|d| {
                let tab = d.get_temp::<PortalTabId>(PortalNavigationDrag::rendering_tab_id());
                d.insert_temp(Id::new("favorite-resource-link"), (tab, self.clone()));
            });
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
            Self::Split { target, side } => {
                app.open_split_tab_with(target, app.tabs.active_pane(), side, None, after_open);
                true
            }
            Self::DirectoryLink { background, .. } | Self::AzureLink { background, .. } => {
                let target = self.target().clone();
                let seed_tab = move |app: &mut MyApp, tab| {
                    self.seed_tab(app, tab);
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

    pub(crate) fn seed_tab(&self, app: &mut MyApp, tab: PortalTabId) {
        match self {
            Self::DirectoryLink { account, .. } => {
                if app.demo_allows_account(account.account_id)
                    && app.demo_allows_tenant(account.tenant_id)
                {
                    Self::seed_authentication(app, tab, Some(*account));
                }
            }
            Self::AzureLink {
                tenant_id,
                subscription_search,
                ..
            } => {
                if let Some(tenant_id) = tenant_id {
                    Self::seed_tenant(app, tab, *tenant_id);
                }
                if let Some(name) = subscription_search
                    && let Some(content) = app.azure_content_for_tab_mut(tab)
                {
                    content.resource_search = name.to_string();
                }
            }
            Self::Current(_) | Self::Background(_) | Self::Split { .. } => {}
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
        let selection = Self::tenant_account(app, tenant_id);
        Self::seed_authentication(app, tab, selection);
    }

    fn tenant_account(
        app: &MyApp,
        tenant_id: AzureTenantId,
    ) -> Option<AzureBearerAuthenticationSelection> {
        app.account_picker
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
            .and_then(|profile| profile.azure_bearer_selection(AuthSource::Auto).ok())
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

impl MyApp {
    pub(crate) fn handle_link_favorite(&mut self, ui: &Ui) {
        if let Some(tab) = ui.data_mut(|d| {
            let id = Id::new("favorite-tab");
            let tab = d.get_temp::<PortalTabId>(id);
            d.remove::<PortalTabId>(id);
            tab
        }) {
            self.favorite_tab(tab, None);
        }
        let Some((tab, open)) = ui.data_mut(|d| {
            let id = Id::new("favorite-resource-link");
            let open = d.get_temp::<(Option<PortalTabId>, PortalTabOpen)>(id);
            d.remove::<(Option<PortalTabId>, PortalTabOpen)>(id);
            open
        }) else {
            return;
        };
        let tab = tab.unwrap_or_else(|| self.tabs.active_id());
        let Some(content) = self.azure_content_for_tab(tab) else {
            return;
        };
        let authentication = match &open {
            PortalTabOpen::DirectoryLink { account, .. } => Some(*account),
            PortalTabOpen::AzureLink {
                tenant_id: Some(id),
                ..
            } if content.authentication.is_none_or(|a| a.tenant_id != *id) => {
                PortalTabOpen::tenant_account(self, *id)
            }
            _ => content.authentication,
        };
        let target = open.target();
        let devops = target
            .devops_organization()
            .and_then(|org| self.ready_azure_devops_authentication_in(content, org));
        if let Some(address) =
            target.navigation_address(self.ready_azure_authentication_for(authentication), devops)
        {
            self.new_favorite(target.title().into_owned(), Some(address), None, None);
        } else {
            self.favorites.error = Some("Choose an available account for this link first.".into());
        }
    }
}

impl ReflectedTableLink for PortalTabOpen {
    type DefaultSemantics = CloudReflectedTableSemantics;

    fn from_link_response(
        response: &Response,
        build: impl FnOnce() -> Option<Self>,
    ) -> Option<Self> {
        Self::from_link_response(response, build)
    }

    fn from_cell_response(
        response: &Response,
        field: &str,
        text: &str,
        build: impl FnOnce() -> Option<Self>,
    ) -> Option<Self> {
        Self::from_link_with_drag(response, build, |drag| {
            if matches!(field, "name" | "subscription_name" | "display_name")
                && matches!(
                    drag.open().map(PortalTabOpen::target),
                    Some(PortalTabTarget::Subscription(_))
                )
                && !matches!(text.trim(), "" | "—")
            {
                drag.title = text.to_owned();
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::portal_page::PortalPage;
    use eframe::egui::Context;
    use eframe::egui::Event;
    use eframe::egui::Modifiers;
    use eframe::egui::Pos2;
    use eframe::egui::RawInput;
    use eframe::egui::Rect;
    use eframe::egui::Vec2;
    use eframe::egui::accesskit::Action;
    use eframe::egui::accesskit::ActionRequest;
    use eframe::egui::accesskit::TreeId;

    #[test]
    fn navigation_context_menu_offers_split_directions_and_settings() {
        let context = Context::default();
        context.enable_accesskit();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(600.0, 400.0));
        let run = |events| {
            let mut result = None;
            let mut rect = Rect::ZERO;
            let mut output = context.run_ui(
                RawInput {
                    screen_rect: Some(screen),
                    events,
                    ..Default::default()
                },
                |ui| {
                    let response = ui.button("Agent Chat");
                    rect = response.rect;
                    result = PortalTabOpen::from_navigation_response(&response, || {
                        PortalTabTarget::Page(PortalPage::Notebooks)
                    });
                },
            );
            output.textures_delta.clear();
            (output, result, rect)
        };

        let (_, _, button_rect) = run(Vec::new());
        let center = button_rect.center();
        let (menu_frame, _, _) = run(vec![
            Event::PointerMoved(center),
            Event::PointerButton {
                pos: center,
                button: PointerButton::Secondary,
                pressed: true,
                modifiers: Modifiers::NONE,
            },
            Event::PointerButton {
                pos: center,
                button: PointerButton::Secondary,
                pressed: false,
                modifiers: Modifiers::NONE,
            },
        ]);
        let tree = menu_frame.platform_output.accesskit_update.unwrap();
        for expected in [
            "Open in new tab",
            "Split right",
            "Split down",
            "Split settings",
        ] {
            assert!(
                tree.nodes.iter().any(|(_, node)| node
                    .label()
                    .is_some_and(|label| label.starts_with(expected))),
                "missing navigation context menu item {expected:?} in {:?}",
                tree.nodes
                    .iter()
                    .filter_map(|(_, node)| node.label())
                    .collect::<Vec<_>>()
            );
        }
        assert!(!tree.nodes.iter().any(|(_, node)| {
            node.label()
                .is_some_and(|label| label.contains("nav collapsed"))
        }));
        let (target_node, _) = tree
            .nodes
            .iter()
            .find(|(_, node)| node.label() == Some("Split right"))
            .expect("Split right should exist");
        let (_, chosen, _) = run(vec![Event::AccessKitActionRequest(ActionRequest {
            action: Action::Click,
            target_tree: TreeId::ROOT,
            target_node: *target_node,
            data: None,
        })]);
        assert_eq!(
            chosen,
            Some(PortalTabOpen::Split {
                target: PortalTabTarget::Page(PortalPage::Notebooks),
                side: PortalSplitSide::Right,
            })
        );
    }
}
