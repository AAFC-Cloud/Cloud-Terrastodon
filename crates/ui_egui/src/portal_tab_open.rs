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
use eframe::egui::PointerButton;
use eframe::egui::Response;

/// Open a destination using the current tab policy, in a background tab, or in a split pane.
#[derive(Debug, PartialEq, Eq)]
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
        let mut background = false;
        let mut split = None;
        response.context_menu(|ui| {
            background = menu_item(ui, "Open in new tab", None);
            ui.separator();
            if menu_item(ui, "Split right", None) {
                split = Some(PortalSplitSide::Right);
            }
            if menu_item(ui, "Split down", None) {
                split = Some(PortalSplitSide::Bottom);
            }
            ui.separator();
            PortalNavigationPreferences::split_menu(ui);
        });
        if background {
            return Some(Self::Background(target()));
        }
        if let Some(side) = split {
            return Some(Self::Split {
                target: target(),
                side,
            });
        }
        Self::from_link_with_drag(response, || Some(Self::Current(target())), configure)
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
                && matches!(drag.open.target(), PortalTabTarget::Subscription(_))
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
