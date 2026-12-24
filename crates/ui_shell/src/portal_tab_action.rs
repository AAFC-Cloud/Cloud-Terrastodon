use crate::portal_pane_id::PortalPaneId;
use crate::portal_split_side::PortalSplitSide;
use crate::portal_tab_drag::PortalTabDrag;
use crate::portal_tab_group_id::PortalTabGroupId;
use crate::portal_tab_id::PortalTabId;
use crate::portal_window_id::PortalWindowId;
use eframe::egui::Color32;
use eframe::egui::Modifiers;

/// Sidebar and keyboard tab actions applied after rendering the current tab order.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PortalTabAction {
    Open,
    OpenInPane(PortalPaneId),
    OpenBelow(PortalTabId),
    OpenInGroup(PortalTabGroupId),
    Select(PortalTabId, Modifiers),
    KeepOpen(PortalTabId),
    ExitSplit(PortalTabId),
    Split(PortalTabId, PortalSplitSide),
    MoveToNewWindow(PortalTabId),
    MoveToWindow(PortalTabId, PortalWindowId),
    MergeWindowInto(PortalWindowId, PortalWindowId),
    Refresh(PortalTabId),
    Duplicate(PortalTabId),
    Close(PortalTabId),
    CloseOthers(PortalTabId),
    CloseBelow(PortalTabId),
    CloseGroup(PortalTabGroupId),
    Reopen,
    SetPinned(PortalTabId, bool),
    MoveToTop(PortalTabId),
    MoveToBottom(PortalTabId),
    MoveBefore(PortalTabId, PortalTabId),
    MoveAfter(PortalTabId, PortalTabId),
    MoveOutsideGroups(PortalTabId),
    MoveToPane(PortalTabDrag, PortalPaneId),
    MoveSelectedBeside {
        anchor: PortalTabId,
        target: PortalTabId,
        before: bool,
    },
    MoveSelectedToEnd(PortalTabId),
    MoveGroup(PortalTabGroupId, PortalTabId, bool),
    MoveGroupToEnd(PortalTabGroupId),
    GroupWith(PortalTabId, PortalTabId),
    CreateGroup(PortalTabId),
    MoveToGroup(PortalTabId, PortalTabGroupId),
    RemoveFromGroup(PortalTabId),
    Ungroup(PortalTabGroupId),
    ToggleGroup(PortalTabGroupId),
    RenameGroup(PortalTabGroupId, String),
    SetGroupColor(PortalTabGroupId, Color32),
}
