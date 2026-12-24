use crate::portal_navigation_preferences::PortalNavigationPreferences;
use crate::portal_route::PortalRoute;
use crate::portal_split_side::PortalSplitSide;
use crate::portal_tab::PortalTab;
use crate::portal_tab_action::PortalTabAction;
use crate::portal_tab_metadata::PortalTabMetadata;
use crate::portal_tabs::PortalTabs;
use eframe::egui::Button;
use eframe::egui::Key;
use eframe::egui::KeyboardShortcut;
use eframe::egui::Modifiers;
use eframe::egui::Ui;

pub const NEW_TAB_SHORTCUT: KeyboardShortcut = KeyboardShortcut::new(Modifiers::CTRL, Key::T);
pub const CLOSE_TAB_SHORTCUT: KeyboardShortcut = KeyboardShortcut::new(Modifiers::CTRL, Key::W);
pub const REOPEN_TAB_SHORTCUT: KeyboardShortcut =
    KeyboardShortcut::new(Modifiers::CTRL.plus(Modifiers::SHIFT), Key::T);
pub const DUPLICATE_TAB_SHORTCUT: KeyboardShortcut =
    KeyboardShortcut::new(Modifiers::CTRL.plus(Modifiers::SHIFT), Key::K);
pub const REFRESH_TAB_SHORTCUT: KeyboardShortcut = KeyboardShortcut::new(Modifiers::CTRL, Key::R);

pub fn show_portal_tab_menu<R: PortalRoute, M: PortalTabMetadata<R>>(
    ui: &mut Ui,
    tabs: &PortalTabs<R, M>,
    tab: &PortalTab<R, M>,
    can_refresh: bool,
    action: &mut Option<PortalTabAction>,
) {
    let id = tab.id;
    if menu_item(ui, "New tab below", None) {
        *action = Some(PortalTabAction::OpenBelow(id));
    }
    if !tab.pinned {
        ui.menu_button("Add tab to group", |ui| {
            if menu_item(ui, "New group with a Home tab", None) {
                *action = Some(PortalTabAction::CreateGroup(id));
            }
            for group in tabs.groups().filter(|group| {
                Some(group.id) != tab.group && tabs.group_pane(group.id) == Some(tab.pane)
            }) {
                if menu_item(ui, group.label(), None) {
                    *action = Some(PortalTabAction::MoveToGroup(id, group.id));
                }
            }
        });
    }
    if tab.group.is_some() && menu_item(ui, "Remove from group", None) {
        *action = Some(PortalTabAction::RemoveFromGroup(id));
    }
    ui.separator();
    ui.add_enabled_ui(can_refresh, |ui| {
        if menu_item(ui, "Refresh", Some(REFRESH_TAB_SHORTCUT)) {
            *action = Some(PortalTabAction::Refresh(id));
        }
    });
    if menu_item(ui, "Duplicate tab", Some(DUPLICATE_TAB_SHORTCUT)) {
        *action = Some(PortalTabAction::Duplicate(id));
    }
    ui.menu_button("Move tab to", |ui| {
        if menu_item(ui, "Top", None) {
            *action = Some(PortalTabAction::MoveToTop(id));
        }
        if menu_item(ui, "Bottom", None) {
            *action = Some(PortalTabAction::MoveToBottom(id));
        }
    });
    if menu_item(ui, if tab.pinned { "Unpin tab" } else { "Pin tab" }, None) {
        *action = Some(PortalTabAction::SetPinned(id, !tab.pinned));
    }
    if tab.preview && menu_item(ui, "Keep open", None) {
        *action = Some(PortalTabAction::KeepOpen(id));
    }
    if menu_item(ui, "Split tab right", None) {
        *action = Some(PortalTabAction::Split(id, PortalSplitSide::Right));
    }
    if menu_item(ui, "Split tab below", None) {
        *action = Some(PortalTabAction::Split(id, PortalSplitSide::Bottom));
    }
    if tabs.is_split() && menu_item(ui, "Exit split view", None) {
        *action = Some(PortalTabAction::ExitSplit(id));
    }
    let moving = tabs.dragged_tabs(id);
    let source_window = tabs.tab_window(id);
    ui.add_enabled_ui(tabs.can_tear_off(&moving), |ui| {
        if menu_item(ui, "Move to new window", None) {
            *action = Some(PortalTabAction::MoveToNewWindow(id));
        }
    });
    if tabs.windows().len() > 1
        && let Some(source) = source_window
    {
        let other_windows: Vec<_> = tabs
            .windows()
            .iter()
            .map(|window| window.id)
            .filter(|&other| other != source)
            .collect();
        if !other_windows.is_empty() {
            ui.menu_button("Move to window", |ui| {
                for &destination in &other_windows {
                    if menu_item(ui, &destination.label(), None) {
                        *action = Some(PortalTabAction::MoveToWindow(id, destination));
                    }
                }
            });
            if !source.is_root() {
                if other_windows.len() == 1 {
                    let destination = other_windows[0];
                    if menu_item(
                        ui,
                        &format!("Merge window into {}", destination.label()),
                        None,
                    ) {
                        *action = Some(PortalTabAction::MergeWindowInto(source, destination));
                    }
                } else {
                    ui.menu_button("Merge window into", |ui| {
                        for &destination in &other_windows {
                            if menu_item(ui, &destination.label(), None) {
                                *action =
                                    Some(PortalTabAction::MergeWindowInto(source, destination));
                            }
                        }
                    });
                }
            }
        }
    }
    ui.separator();
    PortalNavigationPreferences::split_menu(ui);
    ui.separator();
    if menu_item(ui, "Close tab", Some(CLOSE_TAB_SHORTCUT)) {
        *action = Some(PortalTabAction::Close(id));
    }
    ui.add_enabled_ui(
        tabs.iter_in_pane(tab.pane)
            .any(|(_, other, _)| other.id != id && !other.pinned),
        |ui| {
            if menu_item(ui, "Close other tabs", None) {
                *action = Some(PortalTabAction::CloseOthers(id));
            }
        },
    );
    ui.add_enabled_ui(
        tabs.iter_in_pane(tab.pane)
            .skip_while(|(_, other, _)| other.id != id)
            .skip(1)
            .any(|(_, other, _)| !other.pinned),
        |ui| {
            if menu_item(ui, "Close tabs below", None) {
                *action = Some(PortalTabAction::CloseBelow(id));
            }
        },
    );
    ui.separator();
    show_reopen_tab_item(ui, tabs, action);
}

pub fn show_reopen_tab_item<R: PortalRoute, M: PortalTabMetadata<R>>(
    ui: &mut Ui,
    tabs: &PortalTabs<R, M>,
    action: &mut Option<PortalTabAction>,
) {
    ui.add_enabled_ui(tabs.can_reopen_closed(), |ui| {
        if menu_item(ui, "Reopen closed tab", Some(REOPEN_TAB_SHORTCUT)) {
            *action = Some(PortalTabAction::Reopen);
        }
    });
}

pub fn menu_item(ui: &mut Ui, label: &str, shortcut: Option<KeyboardShortcut>) -> bool {
    let mut button = Button::new(label).frame_when_inactive(false);
    if let Some(shortcut) = shortcut {
        button = button.shortcut_text(ui.ctx().format_shortcut(&shortcut));
    }
    if ui.add(button).clicked() {
        ui.close();
        true
    } else {
        false
    }
}
