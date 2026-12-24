use crate::portal_navigation_preferences::PortalNavigationPreferences;
use crate::portal_route::PortalRoute;
use crate::portal_split_side::PortalSplitSide;
use crate::portal_tab_menu::menu_item;
use crate::shell_navigation_drag::ShellNavigationDrag;
use eframe::egui::PointerButton;
use eframe::egui::Response;

/// Open a destination using the current tab policy, in a background tab, or in a split pane.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShellTabOpen<R> {
    Current(R),
    Background(R),
    Split { target: R, side: PortalSplitSide },
}

impl<R> ShellTabOpen<R> {
    #[must_use]
    pub fn target(&self) -> &R {
        match self {
            Self::Current(target) | Self::Background(target) | Self::Split { target, .. } => target,
        }
    }

    #[must_use]
    pub fn into_target(self) -> R {
        match self {
            Self::Current(target) | Self::Background(target) | Self::Split { target, .. } => target,
        }
    }

    #[must_use]
    pub fn in_background(self) -> Self {
        match self {
            Self::Current(target) => Self::Background(target),
            Self::Background(_) | Self::Split { .. } => self,
        }
    }

    #[must_use]
    pub fn opens_in_background(response: &Response) -> bool {
        response.middle_clicked()
            || (response.clicked_by(PointerButton::Primary)
                && response
                    .ctx
                    .input(|input| input.modifiers.ctrl || input.modifiers.command))
    }
}

impl<R> ShellTabOpen<R>
where
    R: PortalRoute + Send + Sync,
{
    pub fn from_response(response: &Response, target: impl FnOnce() -> R) -> Option<Self> {
        Self::from_link_with_drag(response, target, |_| {})
    }

    pub fn from_link_with_drag(
        response: &Response,
        target: impl FnOnce() -> R,
        configure: impl FnOnce(&mut ShellNavigationDrag<R>),
    ) -> Option<Self> {
        if Self::opens_in_background(response) {
            Some(Self::Background(target()))
        } else if response.clicked() {
            Some(Self::Current(target()))
        } else {
            ShellNavigationDrag::register(response, || Some(target()), configure);
            None
        }
    }

    /// Handle drag, click, middle/Ctrl-click, and a right-click split menu for a navigation item.
    pub fn from_navigation_response(
        response: &Response,
        target: impl FnOnce() -> R,
    ) -> Option<Self> {
        Self::from_navigation_item(response, target, |_| {})
    }

    pub fn from_navigation_item(
        response: &Response,
        target: impl FnOnce() -> R,
        configure: impl FnOnce(&mut ShellNavigationDrag<R>),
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
        Self::from_link_with_drag(response, target, configure)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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

    #[derive(Clone, Debug, Eq, PartialEq)]
    enum TestRoute {
        Home,
        Reviews,
    }

    impl PortalRoute for TestRoute {
        fn home() -> Self {
            Self::Home
        }
    }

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
                    let response = ui.button("Reviews");
                    rect = response.rect;
                    result =
                        ShellTabOpen::from_navigation_response(&response, || TestRoute::Reviews);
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
                "missing navigation context menu item {expected:?}"
            );
        }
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
            Some(ShellTabOpen::Split {
                target: TestRoute::Reviews,
                side: PortalSplitSide::Right,
            })
        );
    }
}
