use crate::portal_navigation_preferences::PortalNavigationPreferences;
use crate::portal_pane::PortalPane;
use crate::portal_pane_id::PortalPaneId;
use crate::portal_pane_layout::PortalPaneLayout;
use crate::portal_route::PortalRoute;
use crate::portal_split_side::PortalSplitSide;
use crate::portal_tab::PortalTab;
use crate::portal_tab_group::PortalTabGroup;
use crate::portal_tab_group_id::PortalTabGroupId;
use crate::portal_tab_id::PortalTabId;
use crate::portal_tab_metadata::PortalTabMetadata;
use crate::portal_window::PortalWindow;
use crate::portal_window_id::PortalWindowId;
use crate::sidebar_state::SidebarState;
use eframe::egui::Color32;
use eframe::egui::Modifiers;
use eframe::egui::Pos2;
use eframe::egui::Rect;
use eframe::egui::Vec2;
use std::collections::HashMap;
use std::collections::HashSet;
use std::mem;
use std::ops::Range;

const MAX_CLOSED_TABS: usize = 32;

/// Owns the open tabs, OS windows, split panes, tab groups, and selection.
/// Closing the last tab opens a fresh Home preview.
pub struct PortalTabs<R, M = ()> {
    tabs: Vec<PortalTab<R, M>>,
    active: usize,
    windows: Vec<PortalWindow>,
    active_window: PortalWindowId,
    panes: HashMap<PortalPaneId, PortalPane>,
    pub navigation: PortalNavigationPreferences,
    selected: HashSet<PortalTabId>,
    // Pinned tabs occupy the first positions. Each tab group's members are contiguous.
    groups: Vec<PortalTabGroup>,
    closed: Vec<(usize, PortalTab<R, M>)>,
    next_tab_id: u64,
    next_pane_id: u64,
    next_group_id: u64,
    next_window_id: u64,
}

impl<R, M> Default for PortalTabs<R, M>
where
    R: PortalRoute,
    M: PortalTabMetadata<R>,
{
    fn default() -> Self {
        Self {
            tabs: vec![PortalTab::new(PortalTabId(0), R::home(), true)],
            active: 0,
            windows: vec![PortalWindow::root(PortalTabId(0))],
            active_window: PortalWindowId::ROOT,
            panes: HashMap::from([(PortalPaneId::default(), PortalPane::new(PortalTabId(0)))]),
            navigation: PortalNavigationPreferences::default(),
            selected: HashSet::new(),
            groups: Vec::new(),
            closed: Vec::new(),
            next_tab_id: 1,
            next_pane_id: 1,
            next_group_id: 0,
            next_window_id: 1,
        }
    }
}

impl<R, M> PortalTabs<R, M>
where
    R: PortalRoute,
    M: PortalTabMetadata<R>,
{
    #[must_use]
    pub fn active_meta(&self) -> &M {
        &self.tabs[self.active].meta
    }

    pub fn active_meta_mut(&mut self) -> &mut M {
        &mut self.tabs[self.active].meta
    }

    /// Keep panes, groups, and recently closed tabs usable after a permanent deletion.
    pub fn redirect_deleted(&mut self, deleted: impl Fn(&R) -> bool) {
        for tab in self
            .tabs
            .iter_mut()
            .chain(self.closed.iter_mut().map(|(_, tab)| tab))
        {
            tab.redirect_deleted(&deleted);
        }
    }

    pub fn tab_mut(&mut self, id: PortalTabId) -> Option<&mut PortalTab<R, M>> {
        self.tabs.iter_mut().find(|tab| tab.id == id)
    }

    #[must_use]
    pub fn active(&self) -> &R {
        self.tabs[self.active].target()
    }

    #[must_use]
    pub fn active_id(&self) -> PortalTabId {
        self.tabs[self.active].id
    }

    #[must_use]
    pub fn active_index(&self) -> usize {
        self.active
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.tabs.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.tabs.is_empty()
    }

    /// Find the next or previous tab in the active pane's rail order, wrapping at its ends.
    #[must_use]
    pub fn adjacent_tab(&self, backwards: bool) -> Option<PortalTabId> {
        let pane = self.active_pane();
        let mut order = (self.active + 1..self.tabs.len()).chain(0..self.active);
        let in_active_pane = |&index: &usize| self.tabs[index].pane == pane;
        let index = if backwards {
            order.rfind(in_active_pane)
        } else {
            order.find(in_active_pane)
        };
        index.map(|index| self.tabs[index].id)
    }

    #[must_use]
    pub fn index_of(&self, id: PortalTabId) -> Option<usize> {
        self.tabs.iter().position(|tab| tab.id == id)
    }

    #[must_use]
    pub fn tab(&self, id: PortalTabId) -> Option<&PortalTab<R, M>> {
        self.tabs.iter().find(|tab| tab.id == id)
    }

    #[must_use]
    pub fn retains_tab(&self, id: PortalTabId) -> bool {
        self.tab(id).is_some() || self.closed.iter().any(|(_, tab)| tab.id == id)
    }

    #[must_use]
    pub fn window_layout(&self, window: PortalWindowId) -> &PortalPaneLayout {
        self.window(window)
            .map_or(&self.windows[0].layout, |entry| &entry.layout)
    }

    #[must_use]
    pub fn is_split(&self) -> bool {
        self.window_is_split(self.active_window)
    }

    #[must_use]
    pub fn window_is_split(&self, window: PortalWindowId) -> bool {
        self.window(window).is_some_and(PortalWindow::is_split)
    }

    #[must_use]
    pub fn active_window(&self) -> PortalWindowId {
        self.active_window
    }

    #[must_use]
    pub fn windows(&self) -> &[PortalWindow] {
        &self.windows
    }

    #[must_use]
    pub fn window(&self, id: PortalWindowId) -> Option<&PortalWindow> {
        self.windows.iter().find(|window| window.id == id)
    }

    pub fn window_mut(&mut self, id: PortalWindowId) -> Option<&mut PortalWindow> {
        self.windows.iter_mut().find(|window| window.id == id)
    }

    #[must_use]
    pub fn secondary_window_ids(&self) -> Vec<PortalWindowId> {
        self.windows
            .iter()
            .filter(|window| !window.id.is_root())
            .map(|window| window.id)
            .collect()
    }

    #[must_use]
    pub fn pane_window(&self, pane: PortalPaneId) -> Option<PortalWindowId> {
        self.windows
            .iter()
            .find(|window| window.layout.contains_pane(pane))
            .map(|window| window.id)
    }

    #[must_use]
    pub fn tab_window(&self, tab: PortalTabId) -> Option<PortalWindowId> {
        self.tab(tab).and_then(|tab| self.pane_window(tab.pane))
    }

    #[must_use]
    pub fn tabs_in_window(&self, window: PortalWindowId) -> Vec<PortalTabId> {
        let Some(entry) = self.window(window) else {
            return Vec::new();
        };
        self.tabs
            .iter()
            .filter(|tab| entry.layout.contains_pane(tab.pane))
            .map(|tab| tab.id)
            .collect()
    }

    pub fn set_active_window_for_render(&mut self, window: PortalWindowId) {
        if let Some(active_tab) = self.window(window).map(|entry| entry.active) {
            self.active_window = window;
            if let Some(index) = self.index_of(active_tab) {
                self.active = index;
            }
        }
    }

    #[must_use]
    pub fn window_navigation(&self, window: PortalWindowId) -> SidebarState {
        self.window(window)
            .map_or(SidebarState::icons_only(), |entry| entry.navigation)
    }

    pub fn set_window_navigation(&mut self, window: PortalWindowId, state: SidebarState) {
        if let Some(entry) = self.window_mut(window) {
            entry.navigation = state;
        }
    }

    /// True when detaching `tabs` creates a meaningful separate OS window instead of
    /// detaching the sole remaining tab of a window that already owns only that tab.
    #[must_use]
    pub fn can_tear_off(&self, tabs: &[PortalTabId]) -> bool {
        let valid: Vec<_> = tabs
            .iter()
            .copied()
            .filter(|&id| self.index_of(id).is_some())
            .collect();
        if valid.is_empty() {
            return false;
        }
        let Some(source_window) = self.tab_window(valid[0]) else {
            return false;
        };
        let window_tabs = self.tabs_in_window(source_window);
        // Never tear off the only tab(s) of a single-window session or an already-isolated secondary window.
        window_tabs.len() > valid.len()
            || (source_window.is_root() && self.windows.len() > 1 && !window_tabs.is_empty())
    }

    /// Move `tabs` into a newly created secondary OS window anchored at `initial_position`.
    pub fn tear_off_tabs(
        &mut self,
        tabs: &[PortalTabId],
        initial_position: Option<Pos2>,
        initial_size: Vec2,
    ) -> Option<PortalWindowId> {
        if !self.can_tear_off(tabs) {
            return None;
        }
        let first = tabs
            .iter()
            .copied()
            .find(|&id| self.index_of(id).is_some())?;
        let new_pane = PortalPaneId(self.next_pane_id);
        self.next_pane_id += 1;
        let new_window = PortalWindowId(self.next_window_id);
        self.next_window_id += 1;
        self.panes.insert(new_pane, PortalPane::new(first));
        self.windows.push(PortalWindow::secondary(
            new_window,
            new_pane,
            first,
            initial_position,
            initial_size,
        ));
        self.move_tabs_to_pane(tabs, new_pane);
        self.active_window = new_window;
        if let Some(index) = self.index_of(first) {
            self.select_index(index);
        }
        Some(new_window)
    }

    /// Open `target` directly inside a newly spawned secondary OS window anchored at `initial_position`.
    pub fn open_in_new_window(
        &mut self,
        target: R,
        initial_position: Option<Pos2>,
        initial_size: Vec2,
    ) -> PortalWindowId {
        let new_pane = PortalPaneId(self.next_pane_id);
        self.next_pane_id += 1;
        let new_window = PortalWindowId(self.next_window_id);
        self.next_window_id += 1;
        let mut tab = self.new_tab(target, false);
        tab.pane = new_pane;
        let tab_id = tab.id;
        self.tabs.push(tab);
        self.panes.insert(new_pane, PortalPane::new(tab_id));
        self.windows.push(PortalWindow::secondary(
            new_window,
            new_pane,
            tab_id,
            initial_position,
            initial_size,
        ));
        self.active_window = new_window;
        if let Some(index) = self.index_of(tab_id) {
            self.select_index(index);
        }
        new_window
    }

    /// Move `tabs` into the active pane of `target_window`.
    pub fn move_tabs_to_window(&mut self, tabs: &[PortalTabId], target_window: PortalWindowId) {
        let Some(destination) = self.window(target_window).and_then(|window| {
            self.tab(window.active)
                .map(|tab| tab.pane)
                .filter(|&pane| window.layout.contains_pane(pane))
                .or_else(|| Some(window.layout.first_pane()))
        }) else {
            return;
        };
        self.move_tabs_to_pane(tabs, destination);
    }

    /// Move every tab from `source` window into `target` window and retire `source`.
    pub fn merge_window_into(&mut self, source: PortalWindowId, target: PortalWindowId) {
        if source == target {
            return;
        }
        let tabs = self.tabs_in_window(source);
        if tabs.is_empty() {
            return;
        }
        self.move_tabs_to_window(&tabs, target);
    }

    /// Close a secondary OS window and move all of its tabs to the recently-closed stack.
    pub fn close_window(&mut self, window: PortalWindowId) -> Vec<R> {
        if window.is_root() {
            return Vec::new();
        }
        let tabs = self.tabs_in_window(window);
        let closed = self.close_tabs(&tabs);
        self.repair_panes();
        closed
    }

    #[must_use]
    pub fn active_pane(&self) -> PortalPaneId {
        self.tabs
            .get(self.active)
            .map_or(PortalPaneId::default(), |tab| tab.pane)
    }

    #[must_use]
    pub fn pane_active(&self, pane: PortalPaneId) -> Option<PortalTabId> {
        self.panes.get(&pane).map(|pane| pane.active)
    }

    #[must_use]
    pub fn navigation_bars_hidden(&self, pane: PortalPaneId) -> bool {
        self.panes
            .get(&pane)
            .is_some_and(|pane| pane.navigation_bars_hidden)
    }

    pub(crate) fn toggle_navigation_bars(&mut self) {
        if let Some(pane) = self.panes.get_mut(&self.active_pane()) {
            pane.navigation_bars_hidden = !pane.navigation_bars_hidden;
        }
    }

    #[cfg(test)]
    #[must_use]
    pub fn pane_expanded(&self, pane: PortalPaneId) -> bool {
        self.panes
            .get(&pane)
            .is_some_and(|pane| pane.tabs_rail.expanded)
    }

    #[cfg(test)]
    pub fn set_pane_expanded(&mut self, pane: PortalPaneId, expanded: bool) {
        if let Some(pane) = self.panes.get_mut(&pane) {
            pane.tabs_rail.expanded = expanded;
        }
    }

    #[must_use]
    pub fn pane_tabs_rail(&self, pane: PortalPaneId) -> SidebarState {
        self.panes
            .get(&pane)
            .map_or(SidebarState::expanded(), |pane| pane.tabs_rail)
    }

    pub fn set_pane_tabs_rail(&mut self, pane: PortalPaneId, state: SidebarState) {
        if let Some(pane) = self.panes.get_mut(&pane) {
            pane.tabs_rail = state;
        }
    }

    #[must_use]
    pub fn pane_main_navigation(&self, pane: PortalPaneId) -> SidebarState {
        self.panes
            .get(&pane)
            .map_or(SidebarState::icons_only(), |pane| pane.main_navigation)
    }

    pub fn set_pane_main_navigation(&mut self, pane: PortalPaneId, state: SidebarState) {
        if let Some(pane) = self.panes.get_mut(&pane) {
            pane.main_navigation = state;
        }
    }

    #[must_use]
    pub fn pane_resource_navigation(&self, pane: PortalPaneId) -> SidebarState {
        self.panes
            .get(&pane)
            .map_or(SidebarState::expanded(), |pane| pane.resource_navigation)
    }

    pub fn set_pane_resource_navigation(&mut self, pane: PortalPaneId, state: SidebarState) {
        if let Some(pane) = self.panes.get_mut(&pane) {
            pane.resource_navigation = state;
        }
    }

    pub fn iter_in_pane(
        &self,
        pane: PortalPaneId,
    ) -> impl Iterator<Item = (usize, &PortalTab<R, M>, bool)> {
        let active = self.pane_active(pane);
        self.tabs
            .iter()
            .enumerate()
            .filter(move |(_, tab)| tab.pane == pane)
            .map(move |(index, tab)| (index, tab, Some(tab.id) == active))
    }

    #[must_use]
    pub fn is_selected(&self, tab: PortalTabId) -> bool {
        self.selected.contains(&tab)
    }

    pub fn select_from_rail(&mut self, tab: PortalTabId, modifiers: Modifiers) {
        let Some(index) = self.index_of(tab) else {
            return;
        };
        let pane = self.tabs[index].pane;
        if modifiers.shift {
            let first = self
                .pane_active(pane)
                .and_then(|active| self.index_of(active))
                .unwrap_or(index);
            self.selected.clear();
            self.selected.extend(
                self.tabs[first.min(index)..=first.max(index)]
                    .iter()
                    .filter(|tab| tab.pane == pane)
                    .map(|tab| tab.id),
            );
        } else if modifiers.command || modifiers.ctrl {
            if !self.selected.remove(&tab) {
                if self.selected.is_empty() && Some(tab) != self.pane_active(pane) {
                    self.selected.extend(self.pane_active(pane));
                }
                self.selected.insert(tab);
            }
        } else {
            self.select(index);
        }
    }

    #[must_use]
    pub fn dragged_tabs(&self, tab: PortalTabId) -> Vec<PortalTabId> {
        if self.is_selected(tab) {
            self.tabs
                .iter()
                .filter(|tab| self.selected.contains(&tab.id))
                .map(|tab| tab.id)
                .collect()
        } else {
            vec![tab]
        }
    }

    /// All new panes, including dragged tab selections, use the same defaults.
    /// A center drop into an existing pane leaves its layout alone.
    fn split_pane(
        &mut self,
        active: PortalTabId,
        destination: PortalPaneId,
        side: PortalSplitSide,
    ) -> Option<PortalPaneId> {
        let new = PortalPaneId(self.next_pane_id);
        let split_ok = self
            .windows
            .iter_mut()
            .any(|window| window.layout.split(destination, new, side));
        if !split_ok {
            return None;
        }
        self.next_pane_id += 1;
        self.panes.insert(new, self.navigation.new_split(active));
        Some(new)
    }

    pub fn split_tabs(
        &mut self,
        tabs: &[PortalTabId],
        destination: PortalPaneId,
        side: PortalSplitSide,
    ) {
        let Some(first) = tabs
            .iter()
            .copied()
            .find(|&tab| self.index_of(tab).is_some())
        else {
            return;
        };
        let Some(new) = self.split_pane(first, destination, side) else {
            return;
        };
        if !self
            .tabs
            .iter()
            .any(|tab| tab.pane == destination && !tabs.contains(&tab.id))
        {
            let mut home = self.new_tab(R::home(), true);
            home.pane = destination;
            self.tabs.push(home);
        }
        self.move_tabs_to_pane(tabs, new);
    }

    pub fn move_tabs_to_pane(&mut self, tabs: &[PortalTabId], destination: PortalPaneId) {
        if !self.panes.contains_key(&destination) {
            return;
        }
        let moving = |tab: &PortalTab<R, M>| tabs.contains(&tab.id) && tab.pane != destination;
        let Some(first) = self.tabs.iter().find(|tab| moving(tab)).map(|tab| tab.id) else {
            return;
        };
        let (mut moved, mut remaining): (Vec<_>, Vec<_>) =
            mem::take(&mut self.tabs).into_iter().partition(moving);
        let partial_groups: HashSet<_> = remaining.iter().filter_map(|tab| tab.group).collect();
        for tab in &mut moved {
            tab.pane = destination;
            tab.group = tab.group.filter(|group| !partial_groups.contains(group));
        }
        let pinned = remaining.iter().take_while(|tab| tab.pinned).count();
        let moved_pinned = moved.iter().take_while(|tab| tab.pinned).count();
        remaining.splice(pinned..pinned, moved.drain(..moved_pinned));
        remaining.append(&mut moved);
        self.tabs = remaining;
        self.remove_singleton_groups();
        self.repair_panes();
        if let Some(index) = self.index_of(first) {
            self.select_index(index);
        }
    }

    pub fn resize_split(&mut self, marker: PortalPaneId, bounds: Rect, pointer: Pos2) {
        for window in &mut self.windows {
            if let Some(split) = window.layout.divider_mut(marker) {
                split.resize(bounds, pointer);
                return;
            }
        }
    }

    pub fn exit_split(&mut self, focus: PortalTabId) {
        if let Some(index) = self.index_of(focus) {
            let pane = self.tabs[index].pane;
            let Some(window_id) = self.pane_window(pane) else {
                return;
            };
            let Some(window_layout) = self.window(window_id).map(|w| w.layout.clone()) else {
                return;
            };
            for tab in &mut self.tabs {
                if window_layout.contains_pane(tab.pane) {
                    tab.pane = pane;
                }
            }
            self.repair_panes();
            if let Some(index) = self.index_of(focus) {
                self.select(index);
            }
        }
    }

    /// Give tab content its own navigation context for the duration of a draw.
    /// This leaves the visible panes and groups in the tab rails alone.
    pub fn set_active_for_render(&mut self, id: PortalTabId) {
        if let Some(index) = self.index_of(id) {
            self.active = index;
        }
    }

    #[must_use]
    pub fn group(&self, id: PortalTabGroupId) -> Option<&PortalTabGroup> {
        self.groups.iter().find(|group| group.id == id)
    }

    #[must_use]
    pub fn group_pane(&self, id: PortalTabGroupId) -> Option<PortalPaneId> {
        self.tabs
            .iter()
            .find(|tab| tab.group == Some(id))
            .map(|tab| tab.pane)
    }

    #[must_use]
    pub fn group_members(&self, id: PortalTabGroupId) -> Vec<PortalTabId> {
        self.tabs
            .iter()
            .filter(|tab| tab.group == Some(id))
            .map(|tab| tab.id)
            .collect()
    }

    pub fn groups(&self) -> impl Iterator<Item = &PortalTabGroup> {
        self.groups.iter()
    }

    #[must_use]
    pub fn history(&self) -> (&[R], usize) {
        self.tabs[self.active].history()
    }

    pub fn back(&mut self) -> bool {
        self.history()
            .1
            .checked_sub(1)
            .is_some_and(|position| self.go_to(position))
    }

    pub fn forward(&mut self) -> bool {
        self.go_to(self.history().1 + 1)
    }

    /// Move to a visit in this tab, even if another tab has the same destination.
    pub fn go_to(&mut self, position: usize) -> bool {
        self.tabs[self.active].go_to(position)
    }

    /// Record a visit in the current tab, even when the tab is kept open.
    pub fn navigate_current(&mut self, target: R) -> bool {
        self.tabs[self.active].navigate(target)
    }

    pub fn replace_current(&mut self, target: R) {
        self.tabs[self.active].replace_current(target);
    }

    #[must_use]
    pub fn contains(&self, target: &R) -> bool {
        self.tabs.iter().any(|tab| tab.target() == target)
    }

    pub fn iter(&self) -> impl Iterator<Item = (usize, &PortalTab<R, M>, bool)> {
        self.tabs
            .iter()
            .enumerate()
            .map(|(index, tab)| (index, tab, index == self.active))
    }

    /// Start a separate Home preview, even if a Home tab is already open.
    pub fn open_new_tab(&mut self) {
        let tab = self.new_tab(R::home(), true);
        self.insert_and_select(self.tabs.len(), tab);
    }

    pub fn new_tab_below(&mut self, id: PortalTabId) {
        let Some(index) = self.index_of(id) else {
            return;
        };
        let mut tab = self.new_tab(R::home(), true);
        tab.pane = self.tabs[index].pane;
        tab.group = self.tabs[index].group;
        self.insert_and_select((index + 1).max(self.pinned_count()), tab);
    }

    pub fn duplicate(&mut self, id: PortalTabId) {
        let Some(index) = self.index_of(id) else {
            return;
        };
        let mut tab = self.tabs[index].clone();
        tab.id = self.next_tab_id();
        tab.reset_meta();
        tab.preview = false;
        tab.pinned = false;
        self.insert_and_select((index + 1).max(self.pinned_count()), tab);
    }

    /// Navigate within the current preview or start a new preview from a kept tab.
    pub fn open(&mut self, target: R) -> bool {
        if self.tabs[self.active].preview {
            return self.navigate_current(target);
        }
        if self.active() == &target {
            return false;
        }
        let mut tab = self.new_tab(self.active().clone(), true);
        tab.navigate(target);
        self.insert_and_select(self.tabs.len(), tab);
        true
    }

    pub fn open_kept(&mut self, target: R) {
        if let Some(index) = self.find_target(&target) {
            self.tabs[index].preview = false;
            self.select(index);
        } else {
            let tab = self.new_tab(target, false);
            self.insert_and_select(self.tabs.len(), tab);
        }
    }

    /// Open a separate preview tab while preserving the current selection and split.
    pub fn open_background(&mut self, target: R) -> PortalTabId {
        self.open_background_in_pane(target, self.active_pane())
    }

    /// Append to an existing pane without changing the foreground tab or window.
    pub fn open_background_in_pane(&mut self, target: R, pane: PortalPaneId) -> PortalTabId {
        let mut tab = self.new_tab(target, true);
        if self.panes.contains_key(&pane) {
            tab.pane = pane;
        }
        let id = tab.id;
        self.tabs.push(tab);
        id
    }

    /// Open a new tab inside `pane` and focus it.
    pub fn open_in_pane(&mut self, target: R, pane: PortalPaneId) -> PortalTabId {
        let mut tab = self.new_tab(target, false);
        tab.pane = if self.panes.contains_key(&pane) {
            pane
        } else {
            self.active_pane()
        };
        let id = tab.id;
        self.insert_and_select(self.tabs.len(), tab);
        id
    }

    /// Open a new tab in a fresh split beside `destination` and focus it.
    pub fn open_in_split(
        &mut self,
        target: R,
        destination: PortalPaneId,
        side: PortalSplitSide,
    ) -> PortalTabId {
        let destination = if self.panes.contains_key(&destination) {
            destination
        } else {
            self.active_pane()
        };
        let mut tab = self.new_tab(target, false);
        let id = tab.id;
        tab.pane = self
            .split_pane(id, destination, side)
            .unwrap_or(destination);
        self.insert_and_select(self.tabs.len(), tab);
        id
    }

    pub fn select(&mut self, index: usize) {
        self.selected.clear();
        self.select_index(index);
    }

    fn select_index(&mut self, index: usize) {
        if let Some(tab) = self.tabs.get(index) {
            let tab_id = tab.id;
            let tab_pane = tab.pane;
            let tab_group = tab.group;
            if let Some(pane) = self.panes.get_mut(&tab_pane) {
                pane.active = tab_id;
            }
            if let Some(window) = self
                .windows
                .iter_mut()
                .find(|window| window.layout.contains_pane(tab_pane))
            {
                window.active = tab_id;
                self.active_window = window.id;
            }
            self.active = index;
            if let Some(group) = tab_group.and_then(|id| self.group_mut(id)) {
                group.collapsed = false;
            }
        }
    }

    pub fn keep_open(&mut self, index: usize) {
        if let Some(tab) = self.tabs.get_mut(index) {
            tab.preview = false;
        }
    }

    pub fn close(&mut self, index: usize) -> Option<R> {
        if index >= self.tabs.len() {
            return None;
        }
        let previous = self.active_id();
        let removed = self.tabs.remove(index);
        let pane = removed.pane;
        let target = removed.target().clone();
        if let Some(pane_state) = self.panes.get_mut(&pane)
            && pane_state.active == removed.id
            && let Some(adjacent) = self.tabs[index..]
                .iter()
                .find(|tab| tab.pane == pane)
                .or_else(|| self.tabs[..index].iter().rev().find(|tab| tab.pane == pane))
        {
            pane_state.active = adjacent.id;
        }
        if self.closed.len() == MAX_CLOSED_TABS {
            self.closed.remove(0);
        }
        self.closed.push((index, removed));
        self.remove_singleton_groups();
        self.repair_panes();
        if self.tabs.is_empty() {
            self.open_new_tab();
        } else if let Some(active) = self.index_of(previous) {
            self.active = active;
        } else {
            let neighboring_pane = self.tabs[index.min(self.tabs.len() - 1)].pane;
            let next = self
                .pane_active(pane)
                .or_else(|| self.pane_active(neighboring_pane))
                .and_then(|tab| self.index_of(tab))
                .unwrap_or_default();
            self.select_index(next);
        }
        Some(target)
    }

    #[must_use]
    pub fn other_closable_tabs(&self, id: PortalTabId) -> Vec<PortalTabId> {
        let Some(pane) = self.tab(id).map(|tab| tab.pane) else {
            return Vec::new();
        };
        self.tabs
            .iter()
            .filter(|tab| tab.pane == pane && tab.id != id && !tab.pinned)
            .map(|tab| tab.id)
            .collect()
    }

    #[must_use]
    pub fn closable_tabs_below(&self, id: PortalTabId) -> Vec<PortalTabId> {
        let Some(index) = self.index_of(id) else {
            return Vec::new();
        };
        let pane = self.tabs[index].pane;
        self.tabs[index + 1..]
            .iter()
            .filter(|tab| tab.pane == pane && !tab.pinned)
            .map(|tab| tab.id)
            .collect()
    }

    #[must_use]
    pub fn can_reopen_closed(&self) -> bool {
        !self.closed.is_empty()
    }

    pub fn reopen_closed(&mut self) -> bool {
        let Some((position, mut tab)) = self.closed.pop() else {
            return false;
        };
        tab.reset_meta();
        if !self.panes.contains_key(&tab.pane) {
            tab.pane = self.active_pane();
        }
        tab.group = tab
            .group
            .filter(|&group| self.group_pane(group) == Some(tab.pane));
        let position = if tab.pinned {
            position.min(self.pinned_count())
        } else if let Some(range) = tab.group.and_then(|id| self.group_range(id)) {
            position.clamp(range.start, range.end)
        } else {
            tab.group = None;
            self.standalone_insertion(position.clamp(self.pinned_count(), self.tabs.len()))
        };
        self.insert_and_select(position, tab);
        true
    }

    pub fn set_pinned(&mut self, id: PortalTabId, pinned: bool) {
        let Some(index) = self.index_of(id) else {
            return;
        };
        if self.tabs[index].pinned != pinned {
            let position = self.pinned_count();
            self.tabs[index].pinned = pinned;
            self.tabs[index].preview &= !pinned;
            self.move_tab_at(index, position, None);
        }
    }

    /// Move to the first or last position in the tab's current group or rail section.
    pub fn move_to_edge(&mut self, id: PortalTabId, first: bool) {
        let Some(index) = self.index_of(id) else {
            return;
        };
        let tab = &self.tabs[index];
        let range = if tab.pinned {
            0..self.pinned_count()
        } else {
            tab.group
                .and_then(|id| self.group_range(id))
                .unwrap_or_else(|| self.pinned_count()..self.tabs.len())
        };
        self.move_tab_at(
            index,
            if first { range.start } else { range.end },
            tab.group,
        );
    }

    pub fn move_to_ungrouped_end(&mut self, id: PortalTabId) {
        if let Some(index) = self.index_of(id)
            && !self.tabs[index].pinned
        {
            self.move_tab_at(index, self.tabs.len(), None);
        }
    }

    /// Move a group as a block beside another tab or group.
    pub fn move_group(&mut self, source: PortalTabGroupId, target: PortalTabId, before: bool) {
        let (Some(range), Some(destination)) = (self.group_range(source), self.index_of(target))
        else {
            return;
        };
        let position = if let Some(target_range) = self.tabs[destination]
            .group
            .and_then(|id| self.group_range(id))
        {
            if before {
                target_range.start
            } else {
                target_range.end
            }
        } else {
            (destination + usize::from(!before)).max(self.pinned_count())
        };
        self.move_group_at(range, position);
    }

    pub fn move_group_to_end(&mut self, id: PortalTabGroupId) {
        if let Some(range) = self.group_range(id) {
            self.move_group_at(range, self.tabs.len());
        }
    }

    /// Place a tab by an edge of another tab. A group member stays in its group
    /// when reordered against a sibling. Drops from elsewhere flank the whole group.
    pub fn move_tab(&mut self, source: PortalTabId, target: PortalTabId, before: bool) {
        if source == target {
            return;
        }
        let (Some(index), Some(destination)) = (self.index_of(source), self.index_of(target))
        else {
            return;
        };
        let target = &self.tabs[destination];
        if self.tabs[index].pinned != target.pinned || self.tabs[index].pane != target.pane {
            return;
        }
        let group = target
            .group
            .filter(|&group| self.tabs[index].group == Some(group));
        let position = if group.is_none()
            && let Some(range) = target.group.and_then(|id| self.group_range(id))
        {
            if before { range.start } else { range.end }
        } else {
            destination + usize::from(!before)
        };
        self.move_tab_at(index, position, group);
    }

    /// Place a tab with another tab, creating a group when needed.
    pub fn group_tabs(&mut self, source: PortalTabId, target: PortalTabId) {
        if source == target {
            return;
        }
        let (Some(index), Some(destination)) = (self.index_of(source), self.index_of(target))
        else {
            return;
        };
        if self.tabs[index].pinned
            || self.tabs[destination].pinned
            || self.tabs[index].pane != self.tabs[destination].pane
        {
            return;
        }
        if let Some(group) = self.tabs[destination].group {
            self.move_tab_to_group(source, group);
        } else {
            let group = self.create_group();
            self.tabs[destination].group = Some(group);
            self.move_tab_at(index, destination + 1, Some(group));
        }
    }

    /// Group a newly opened destination without adding a synthetic Home tab
    /// or taking focus from the tab which launched the collection.
    pub fn start_named_group(&mut self, id: PortalTabId, name: String) -> Option<PortalTabGroupId> {
        let index = self.index_of(id)?;
        if self.tabs[index].pinned || self.tabs[index].group.is_some() {
            return None;
        }
        let group = self.create_group();
        if let Some(entry) = self.group_mut(group) {
            entry.name = name;
            entry.keep_singleton = true;
        }
        self.tabs[index].group = Some(group);
        Some(group)
    }

    /// Start an interactive group with this tab and a Home tab.
    pub fn create_group_for(&mut self, id: PortalTabId) {
        if self
            .index_of(id)
            .is_none_or(|index| self.tabs[index].pinned)
        {
            return;
        }
        self.remove_from_group(id);
        let Some(index) = self.index_of(id) else {
            return;
        };
        let group = self.create_group();
        self.tabs[index].group = Some(group);
        self.open_in_group(group);
        self.select(index);
    }

    pub fn open_in_group(&mut self, id: PortalTabGroupId) {
        let Some(range) = self.group_range(id) else {
            return;
        };
        let mut tab = self.new_tab(R::home(), true);
        tab.pane = self.tabs[range.start].pane;
        tab.group = Some(id);
        self.insert_and_select(range.end, tab);
    }

    pub fn move_tab_to_group(&mut self, tab: PortalTabId, group: PortalTabGroupId) {
        let (Some(index), Some(range)) = (self.index_of(tab), self.group_range(group)) else {
            return;
        };
        if !self.tabs[index].pinned
            && self.tabs[index].group != Some(group)
            && self.tabs[index].pane == self.tabs[range.start].pane
        {
            self.move_tab_at(index, range.end, Some(group));
        }
    }

    pub fn remove_from_group(&mut self, id: PortalTabId) {
        let Some(index) = self.index_of(id) else {
            return;
        };
        if let Some(range) = self.tabs[index]
            .group
            .and_then(|group| self.group_range(group))
        {
            self.move_tab_at(index, range.end, None);
        }
    }

    pub fn ungroup(&mut self, id: PortalTabGroupId) {
        if let Some(range) = self.group_range(id) {
            for tab in &mut self.tabs[range] {
                tab.group = None;
            }
            self.groups.retain(|group| group.id != id);
        }
    }

    pub fn toggle_group(&mut self, id: PortalTabGroupId) {
        if let Some(group) = self.group_mut(id) {
            group.collapsed = !group.collapsed;
        }
    }

    pub fn set_group_name(&mut self, id: PortalTabGroupId, name: String) {
        if let Some(group) = self.group_mut(id) {
            group.name = name;
        }
    }

    pub fn set_group_color(&mut self, id: PortalTabGroupId, color: Color32) {
        if let Some(group) = self.group_mut(id) {
            group.color = color;
        }
    }

    fn find_target(&self, target: &R) -> Option<usize> {
        if self.active() == target {
            Some(self.active)
        } else {
            self.tabs.iter().position(|tab| tab.target() == target)
        }
    }

    pub fn close_tabs(&mut self, tabs: &[PortalTabId]) -> Vec<R> {
        let indices: Vec<_> = self
            .tabs
            .iter()
            .enumerate()
            .rev()
            .filter_map(|(index, tab)| tabs.contains(&tab.id).then_some(index))
            .collect();
        indices
            .into_iter()
            .filter_map(|index| self.close(index))
            .collect()
    }

    fn insert_and_select(&mut self, index: usize, tab: PortalTab<R, M>) {
        self.panes
            .entry(tab.pane)
            .or_insert_with(|| PortalPane::new(tab.id));
        self.tabs.insert(index, tab);
        self.select(index);
    }

    fn next_tab_id(&mut self) -> PortalTabId {
        let id = PortalTabId(self.next_tab_id);
        self.next_tab_id += 1;
        id
    }

    fn new_tab(&mut self, target: R, preview: bool) -> PortalTab<R, M> {
        let mut tab = PortalTab::new(self.next_tab_id(), target, preview);
        tab.pane = self.active_pane();
        tab
    }

    fn create_group(&mut self) -> PortalTabGroupId {
        let id = PortalTabGroupId(self.next_group_id);
        self.next_group_id += 1;
        self.groups.push(PortalTabGroup::new(id));
        id
    }

    fn group_mut(&mut self, id: PortalTabGroupId) -> Option<&mut PortalTabGroup> {
        self.groups.iter_mut().find(|group| group.id == id)
    }

    fn group_range(&self, id: PortalTabGroupId) -> Option<Range<usize>> {
        let start = self.tabs.iter().position(|tab| tab.group == Some(id))?;
        let end = self.tabs.iter().rposition(|tab| tab.group == Some(id))? + 1;
        Some(start..end)
    }

    fn pinned_count(&self) -> usize {
        self.tabs.iter().take_while(|tab| tab.pinned).count()
    }

    fn standalone_insertion(&self, position: usize) -> usize {
        self.tabs
            .get(position)
            .and_then(|tab| tab.group)
            .and_then(|group| self.group_range(group))
            .filter(|range| position > range.start)
            .map_or(position, |range| range.end)
    }

    fn move_tab_at(&mut self, index: usize, position: usize, group: Option<PortalTabGroupId>) {
        let active = self.active_id();
        let mut tab = self.tabs.remove(index);
        tab.group = group;
        self.tabs
            .insert(position - usize::from(index < position), tab);
        if let Some(index) = self.index_of(active) {
            self.active = index;
        }
        self.remove_singleton_groups();
    }

    fn move_group_at(&mut self, range: Range<usize>, position: usize) {
        let active = self.active_id();
        if position < range.start {
            self.tabs[position..range.end].rotate_right(range.len());
        } else if position > range.end {
            self.tabs[range.start..position].rotate_left(range.len());
        }
        if let Some(index) = self.index_of(active) {
            self.active = index;
        }
    }

    fn remove_singleton_groups(&mut self) {
        self.groups.retain(|group| {
            self.tabs
                .iter()
                .filter(|tab| tab.group == Some(group.id))
                .nth(usize::from(!group.keep_singleton))
                .is_some()
        });
        for tab in &mut self.tabs {
            if tab
                .group
                .is_some_and(|id| !self.groups.iter().any(|group| group.id == id))
            {
                tab.group = None;
            }
        }
    }

    fn repair_panes(&mut self) {
        self.selected
            .retain(|id| self.tabs.iter().any(|tab| tab.id == *id));
        self.panes.retain(|&id, pane| {
            let mut tabs = self.tabs.iter().filter(|tab| tab.pane == id);
            let Some(first) = tabs.next() else {
                return false;
            };
            if first.id != pane.active && !tabs.any(|tab| tab.id == pane.active) {
                pane.active = first.id;
            }
            true
        });

        let mut kept_windows = Vec::with_capacity(self.windows.len());
        for mut window in mem::take(&mut self.windows) {
            let layout = mem::replace(
                &mut window.layout,
                PortalPaneLayout::Pane(PortalPaneId::default()),
            );
            if let Some(retained) = layout.retain(|id| self.panes.contains_key(&id)) {
                window.layout = retained;
                let active_valid = self
                    .tabs
                    .iter()
                    .any(|tab| tab.id == window.active && window.layout.contains_pane(tab.pane));
                if !active_valid {
                    let first_pane = window.layout.first_pane();
                    if let Some(active_id) = self.panes.get(&first_pane).map(|pane| pane.active) {
                        window.active = active_id;
                    }
                }
                kept_windows.push(window);
            } else if window.id.is_root() {
                // Root OS window always stays alive; seed a fresh Home preview tab if emptied.
                let pane_id = if self.panes.contains_key(&PortalPaneId::default()) {
                    let next = PortalPaneId(self.next_pane_id);
                    self.next_pane_id += 1;
                    next
                } else {
                    PortalPaneId::default()
                };
                let mut home = PortalTab::new(self.next_tab_id(), R::home(), true);
                home.pane = pane_id;
                let home_id = home.id;
                self.panes.insert(pane_id, PortalPane::new(home_id));
                self.tabs.push(home);
                window.layout = PortalPaneLayout::Pane(pane_id);
                window.active = home_id;
                kept_windows.push(window);
            }
        }
        if kept_windows.is_empty() {
            let pane_id = PortalPaneId::default();
            let mut home = PortalTab::new(self.next_tab_id(), R::home(), true);
            home.pane = pane_id;
            let home_id = home.id;
            self.panes.insert(pane_id, PortalPane::new(home_id));
            self.tabs.push(home);
            kept_windows.push(PortalWindow::root(home_id));
        }
        self.windows = kept_windows;
        if self.window(self.active_window).is_none() {
            self.active_window = self.windows[0].id;
        }
        if let Some(active_tab) = self.tabs.get(self.active) {
            if let Some(win_id) = self.pane_window(active_tab.pane) {
                self.active_window = win_id;
            }
        } else if let Some(index) = self
            .window(self.active_window)
            .and_then(|window| self.index_of(window.active))
        {
            self.active = index;
        } else {
            self.active = 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sidebar_presentation::SidebarPresentation;

    #[derive(Clone, Debug, Eq, PartialEq)]
    enum TestRoute {
        Home,
        Logs,
        Resources,
        ResourceGroups,
        Subscriptions,
        ManagementGroups,
        StorageAccounts,
        Notebooks,
        About,
        Detail(u32),
    }

    impl PortalRoute for TestRoute {
        fn home() -> Self {
            Self::Home
        }

        fn fallback_after_delete(&self) -> Self {
            match self {
                Self::Detail(_) => Self::Resources,
                other => other.clone(),
            }
        }
    }

    type TestTabs = PortalTabs<TestRoute>;

    #[test]
    fn tab_cycling_wraps_in_the_active_panes_rail_order() {
        let mut tabs = TestTabs::default();
        let home = tabs.active_id();
        let left = tabs.active_pane();
        let logs = tabs.open_background(TestRoute::Logs);
        let resources = tabs.open_background(TestRoute::Resources);
        let about = tabs.open_background(TestRoute::About);
        tabs.split_tabs(&[logs], left, PortalSplitSide::Right);
        let right = tabs.active_pane();
        assert_eq!(tabs.adjacent_tab(false), None);
        assert_eq!(tabs.adjacent_tab(true), None);

        tabs.select(tabs.index_of(home).unwrap());
        assert_eq!(tabs.adjacent_tab(false), Some(resources));
        assert_eq!(tabs.adjacent_tab(true), Some(about));

        tabs.select(tabs.index_of(about).unwrap());
        assert_eq!(tabs.adjacent_tab(false), Some(home));
        assert_eq!(tabs.adjacent_tab(true), Some(resources));
        assert_eq!(tabs.pane_active(right), Some(logs));
    }

    #[test]
    fn tear_off_move_merge_and_close_secondary_windows_maintain_invariants() {
        let mut tabs = TestTabs::default();
        let home = tabs.active_id();
        assert!(!tabs.can_tear_off(&[home]));
        assert!(
            tabs.tear_off_tabs(&[home], None, PortalWindow::DEFAULT_SECONDARY_SIZE)
                .is_none()
        );

        let logs = tabs.open_background(TestRoute::Logs);
        let about = tabs.open_background(TestRoute::About);
        assert!(tabs.can_tear_off(&[logs]));

        let win2 = tabs
            .tear_off_tabs(
                &[logs],
                Some(Pos2::new(200.0, 120.0)),
                PortalWindow::DEFAULT_SECONDARY_SIZE,
            )
            .expect("should spawn secondary window");
        assert_eq!(tabs.windows().len(), 2);
        assert_eq!(tabs.tab_window(logs), Some(win2));
        assert_eq!(tabs.tab_window(home), Some(PortalWindowId::ROOT));
        assert_eq!(
            tabs.window(win2).and_then(|w| w.initial_position),
            Some(Pos2::new(200.0, 120.0))
        );
        assert!(!tabs.can_tear_off(&[logs]));

        tabs.move_tabs_to_window(&[about], win2);
        assert_eq!(tabs.tab_window(about), Some(win2));
        let win2_pane = tabs.tab(logs).unwrap().pane;
        tabs.split_tabs(&[about], win2_pane, PortalSplitSide::Right);
        assert!(tabs.window_is_split(win2));
        assert!(!tabs.window_is_split(PortalWindowId::ROOT));

        tabs.exit_split(logs);
        assert!(!tabs.window_is_split(win2));
        assert_eq!(tabs.tab_window(home), Some(PortalWindowId::ROOT));
        assert_eq!(tabs.tab_window(logs), Some(win2));
        assert_eq!(tabs.tab_window(about), Some(win2));

        tabs.merge_window_into(win2, PortalWindowId::ROOT);
        assert_eq!(tabs.windows().len(), 1);
        assert_eq!(tabs.tab_window(logs), Some(PortalWindowId::ROOT));
        assert_eq!(tabs.tab_window(about), Some(PortalWindowId::ROOT));

        let win3 = tabs
            .tear_off_tabs(&[logs], None, PortalWindow::DEFAULT_SECONDARY_SIZE)
            .expect("should spawn third window");
        assert_eq!(tabs.windows().len(), 2);
        let closed = tabs.close_window(win3);
        assert_eq!(closed, vec![TestRoute::Logs]);
        assert_eq!(tabs.windows().len(), 1);
        assert!(tabs.can_reopen_closed());
        assert!(tabs.reopen_closed());
        assert_eq!(tabs.active(), &TestRoute::Logs);
    }

    #[test]
    fn background_open_keeps_the_active_split_and_creates_a_preview() {
        let mut tabs = TestTabs::default();
        let home = tabs.active_id();
        let logs = TestRoute::Logs;
        tabs.open_kept(logs.clone());
        let active = tabs.active_id();
        let left = tabs.active_pane();
        tabs.split_tabs(&[active], left, PortalSplitSide::Right);
        let right = tabs.active_pane();
        let (visits, cursor) = tabs.history();
        let visits = visits.to_vec();

        tabs.open_background(logs.clone());

        assert_eq!(tabs.active_id(), active);
        assert_eq!(tabs.pane_active(left), Some(home));
        assert_eq!(tabs.pane_active(right), Some(active));
        assert_eq!(tabs.history(), (visits.as_slice(), cursor));
        let (_, new_tab, selected) = tabs.iter().last().unwrap();
        assert_eq!(new_tab.target(), &logs);
        assert_eq!(new_tab.pane, right);
        assert_ne!(new_tab.id, active);
        assert!(new_tab.preview);
        assert!(!selected);
    }

    #[test]
    fn split_selection_and_close_preserve_the_other_pane_and_history() {
        let mut tabs = TestTabs::default();
        let home = tabs.active_id();
        tabs.navigate_current(TestRoute::Resources);
        tabs.open_kept(TestRoute::Logs);
        let logs = tabs.active_id();
        let left = tabs.active_pane();
        tabs.split_tabs(&[logs], left, PortalSplitSide::Right);
        let right = tabs.active_pane();
        assert_eq!(tabs.pane_active(left), Some(home));
        assert_eq!(tabs.pane_active(right), Some(logs));

        tabs.select(tabs.index_of(home).unwrap());
        assert!(tabs.back());
        assert_eq!(tabs.active(), &TestRoute::Home);
        assert_eq!(tabs.pane_active(left), Some(home));
        assert_eq!(tabs.pane_active(right), Some(logs));

        tabs.open_kept(TestRoute::About);
        let about = tabs.active_id();
        assert_eq!(tabs.pane_active(left), Some(about));
        assert_eq!(tabs.pane_active(right), Some(logs));
        tabs.move_to_edge(about, true);
        assert_eq!(tabs.pane_active(left), Some(about));
        assert_eq!(tabs.pane_active(right), Some(logs));

        tabs.close(tabs.index_of(about).unwrap());
        assert!(tabs.is_split());
        assert_eq!(tabs.pane_active(left), Some(home));
        tabs.close(tabs.index_of(home).unwrap());
        assert!(!tabs.is_split());
        assert_eq!(tabs.active_id(), logs);
    }

    #[test]
    fn selected_tabs_can_move_to_new_and_existing_panes_with_independent_rails() {
        let mut tabs = TestTabs::default();
        let home = tabs.active_id();
        let left = tabs.active_pane();
        tabs.open_kept(TestRoute::Resources);
        let resources = tabs.active_id();
        tabs.open_kept(TestRoute::Logs);
        let logs = tabs.active_id();
        tabs.select_from_rail(resources, Modifiers::SHIFT);
        let moving = tabs.dragged_tabs(resources);
        assert_eq!(moving, [resources, logs]);
        tabs.split_tabs(&moving, left, PortalSplitSide::Right);
        let right = tabs.active_pane();
        assert!(!tabs.pane_expanded(right));
        tabs.set_pane_expanded(right, true);
        assert!(tabs.pane_expanded(left));
        assert_eq!(tabs.pane_active(left), Some(home));
        assert_eq!(
            tabs.iter_in_pane(right)
                .map(|(_, tab, _)| tab.id)
                .collect::<Vec<_>>(),
            moving
        );

        tabs.split_tabs(&[logs], right, PortalSplitSide::Bottom);
        let below = tabs.active_pane();
        assert!(!tabs.pane_expanded(below));
        assert!(tabs.pane_expanded(right));
        assert_eq!(tabs.pane_active(left), Some(home));
        assert_eq!(tabs.pane_active(right), Some(resources));
        assert_eq!(tabs.pane_active(below), Some(logs));
        tabs.move_tabs_to_pane(&moving, left);
        assert!(!tabs.is_split());
        assert_eq!(tabs.active_pane(), left);
        assert_eq!(tabs.dragged_tabs(resources), moving);
    }

    #[test]
    fn moving_a_middle_group_member_preserves_the_remaining_group() {
        let mut tabs = TestTabs::default();
        let home = tabs.active_id();
        let original = tabs.active_pane();
        tabs.open_kept(TestRoute::Resources);
        let resources = tabs.active_id();
        tabs.open_kept(TestRoute::About);
        let about = tabs.active_id();
        tabs.group_tabs(resources, home);
        let group = tabs.tab(home).unwrap().group.unwrap();
        tabs.move_tab_to_group(about, group);

        tabs.split_tabs(&[resources], original, PortalSplitSide::Right);
        assert_eq!(tabs.group_members(group), [home, about]);
        assert_eq!(tabs.group_range(group).unwrap().len(), 2);
        assert!(tabs.tab(resources).unwrap().group.is_none());
        assert_eq!(tabs.close_tabs(&tabs.group_members(group)).len(), 2);
        assert_eq!(tabs.active_id(), resources);
        assert!(!tabs.is_split());
    }

    #[test]
    fn grouping_and_reordering_preserve_the_selected_tab_and_dissolve_singletons() {
        let mut tabs = TestTabs::default();
        let home = tabs.active_id();
        tabs.open_kept(TestRoute::Resources);
        let resources = tabs.active_id();
        tabs.open_kept(TestRoute::Logs);
        let logs = tabs.active_id();

        tabs.group_tabs(home, logs);
        let group = tabs.tabs[1].group.unwrap();
        assert_eq!(tabs.tabs[2].id, home);
        assert_eq!(tabs.tabs[2].group, Some(group));
        assert_eq!(tabs.active_id(), logs);

        tabs.move_tab_to_group(resources, group);
        tabs.move_tab(resources, logs, true);
        assert_eq!(tabs.tabs[0].id, resources);
        assert_eq!(tabs.tabs[1].id, logs);
        assert_eq!(tabs.tabs[0].group, Some(group));

        tabs.move_to_ungrouped_end(logs);
        assert_eq!(tabs.tabs[2].group, None);
        assert_eq!(tabs.active_id(), logs);
        tabs.move_tab(home, logs, false);
        assert!(tabs.group(group).is_none());
        assert_eq!(tabs.tabs[0].id, resources);
        assert_eq!(tabs.tabs[0].group, None);
    }

    #[test]
    fn moving_a_group_keeps_both_groups_contiguous_and_after_pins() {
        let mut tabs = TestTabs::default();
        let pinned = tabs.active_id();
        tabs.set_pinned(pinned, true);
        tabs.open_kept(TestRoute::Resources);
        let resources = tabs.active_id();
        tabs.open_kept(TestRoute::ResourceGroups);
        let resource_groups = tabs.active_id();
        tabs.open_kept(TestRoute::Subscriptions);
        let subscriptions = tabs.active_id();
        tabs.open_kept(TestRoute::ManagementGroups);
        let management_groups = tabs.active_id();
        tabs.group_tabs(resource_groups, resources);
        tabs.group_tabs(management_groups, subscriptions);
        let management = tabs.tabs[3].group.unwrap();

        tabs.move_group(management, resource_groups, true);
        assert_eq!(
            tabs.tabs.iter().map(|tab| tab.id).collect::<Vec<_>>(),
            [
                pinned,
                subscriptions,
                management_groups,
                resources,
                resource_groups
            ]
        );
        assert_eq!(tabs.active_id(), management_groups);

        tabs.move_group_to_end(management);
        assert_eq!(
            tabs.tabs.iter().map(|tab| tab.id).collect::<Vec<_>>(),
            [
                pinned,
                resources,
                resource_groups,
                subscriptions,
                management_groups
            ]
        );
        tabs.move_group(management, pinned, true);
        assert_eq!(tabs.tabs[0].id, pinned);
        assert_eq!(tabs.tabs[1].id, subscriptions);
    }

    #[test]
    fn pinning_keeps_the_tab_open_and_moves_it_out_of_a_group() {
        let mut tabs = TestTabs::default();
        let home = tabs.active_id();
        tabs.open_kept(TestRoute::Logs);
        let logs = tabs.active_id();
        tabs.group_tabs(home, logs);
        tabs.select(1);
        tabs.set_pinned(home, true);
        assert_eq!(tabs.tabs[0].id, home);
        assert_eq!(tabs.active_id(), home);
        assert!(tabs.tabs[0].pinned);
        assert!(tabs.groups().next().is_none());

        tabs.open(TestRoute::About);
        assert_eq!(tabs.tabs[0].target(), &TestRoute::Home);
        assert_eq!(tabs.tabs.len(), 3);
    }

    #[test]
    fn reopening_after_batch_close_restores_tab_ids_and_back_history() {
        let mut tabs = TestTabs::default();
        let home = tabs.active_id();
        tabs.set_pinned(home, true);
        let logs = TestRoute::Logs;
        let resources = TestRoute::Resources;
        let subscriptions = TestRoute::Subscriptions;
        tabs.open_kept(logs.clone());
        let logs_id = tabs.active_id();
        tabs.open(resources.clone());
        let resources_id = tabs.active_id();
        tabs.open_kept(subscriptions.clone());
        let subscriptions_id = tabs.active_id();

        assert_eq!(
            tabs.close_tabs(&tabs.closable_tabs_below(logs_id)),
            [subscriptions, resources.clone()]
        );
        assert!(tabs.reopen_closed());
        assert_eq!(tabs.active_id(), resources_id);
        assert!(tabs.back());
        assert_eq!(tabs.active(), &logs);
        assert!(tabs.forward());
        assert_eq!(tabs.active(), &resources);
        assert!(tabs.reopen_closed());
        assert_eq!(tabs.active_id(), subscriptions_id);
        assert_eq!(
            tabs.close_tabs(&tabs.other_closable_tabs(subscriptions_id)),
            [resources, logs]
        );
        assert_eq!(tabs.tabs[0].id, home);
    }

    #[test]
    fn two_home_tabs_can_navigate_to_subscriptions_independently() {
        let mut tabs = TestTabs::default();
        let home = TestRoute::Home;
        let subscriptions = TestRoute::Subscriptions;
        let first_tab = tabs.active_id();
        assert!(tabs.open(subscriptions.clone()));

        tabs.open_new_tab();
        let second_tab = tabs.active_id();
        assert!(tabs.open(subscriptions.clone()));

        assert_eq!(tabs.tabs.len(), 2);
        assert_eq!(tabs.active_id(), second_tab);
        assert_eq!(
            tabs.history(),
            (&[home.clone(), subscriptions.clone()][..], 1)
        );
        assert!(tabs.back());
        assert_eq!(tabs.active(), &home);
        assert_eq!(
            tabs.tab(first_tab).map(PortalTab::target),
            Some(&subscriptions)
        );
    }

    #[test]
    fn navigation_replaces_preview_and_leaves_kept_tabs_open() {
        let mut tabs = TestTabs::default();
        tabs.open(TestRoute::Resources);
        tabs.open(TestRoute::Subscriptions);
        assert_eq!(tabs.tabs.len(), 1);
        assert_eq!(tabs.active(), &TestRoute::Subscriptions);

        tabs.keep_open(0);
        assert!(!tabs.open(TestRoute::Subscriptions));
        tabs.open(TestRoute::ResourceGroups);
        assert_eq!(tabs.tabs.len(), 2);
        assert!(tabs.tabs[1].preview);

        tabs.open(TestRoute::Subscriptions);
        assert_eq!(tabs.active, 1);
        assert_eq!(
            tabs.history(),
            (
                &[
                    TestRoute::Subscriptions,
                    TestRoute::ResourceGroups,
                    TestRoute::Subscriptions
                ][..],
                2
            )
        );
        tabs.select(0);
        tabs.open(TestRoute::Resources);
        assert_eq!(tabs.tabs.len(), 3);
        assert_eq!(tabs.active(), &TestRoute::Resources);
        assert_eq!(tabs.close(0), Some(TestRoute::Subscriptions));
        assert_eq!(tabs.active(), &TestRoute::Resources);
        assert_eq!(tabs.close(0), Some(TestRoute::Subscriptions));
        assert_eq!(tabs.active(), &TestRoute::Resources);
        assert_eq!(tabs.close(0), Some(TestRoute::Resources));
        assert_eq!(tabs.active(), &TestRoute::Home);
    }

    #[test]
    fn home_can_close_and_is_recreated_when_the_last_tab_closes() {
        let mut tabs = TestTabs::default();
        let home = TestRoute::Home;
        let logs = TestRoute::Logs;
        assert!(tabs.tabs[0].preview);

        tabs.open_kept(logs.clone());
        assert_eq!(tabs.close(0), Some(home.clone()));
        assert_eq!(tabs.active(), &logs);
        assert_eq!(tabs.tabs.len(), 1);
        assert_eq!(tabs.close(0), Some(logs));
        assert!(tabs.tabs[0].preview);
        assert_eq!(tabs.history(), (std::slice::from_ref(&home), 0));
        assert_eq!(tabs.close(0), Some(home));
        assert!(!tabs.back());
    }

    #[test]
    fn new_tab_opens_home_with_its_own_history() {
        let mut tabs = TestTabs::default();
        let home = TestRoute::Home;
        let resources = TestRoute::Resources;
        tabs.open(resources.clone());
        tabs.open_new_tab();
        tabs.open_new_tab();

        assert_eq!(tabs.tabs.len(), 3);
        assert!(tabs.tabs[2].preview);
        assert_eq!(tabs.history(), (std::slice::from_ref(&home), 0));
        tabs.select(0);
        assert_eq!(tabs.history(), (&[home, resources][..], 1));
    }

    #[test]
    fn history_replays_in_the_current_tab_and_new_navigation_drops_forward_visits() {
        let mut tabs = TestTabs::default();
        tabs.open_kept(TestRoute::Resources);
        tabs.open(TestRoute::StorageAccounts);
        tabs.open(TestRoute::ResourceGroups);
        assert_eq!(
            tabs.history(),
            (
                &[
                    TestRoute::Resources,
                    TestRoute::StorageAccounts,
                    TestRoute::ResourceGroups
                ][..],
                2
            )
        );

        assert!(tabs.back());
        assert!(tabs.back());
        assert!(!tabs.back());
        assert_eq!(tabs.active, 2);
        assert_eq!(tabs.active(), &TestRoute::Resources);
        assert!(tabs.go_to(2));
        assert_eq!(tabs.active(), &TestRoute::ResourceGroups);
        assert!(tabs.back());
        assert!(tabs.forward());
        assert!(tabs.back());

        tabs.open(TestRoute::Logs);
        assert_eq!(
            tabs.history(),
            (
                &[
                    TestRoute::Resources,
                    TestRoute::StorageAccounts,
                    TestRoute::Logs
                ][..],
                2
            )
        );
        assert!(!tabs.forward());
        assert!(!tabs.go_to(4));
    }

    #[test]
    fn redirect_deleted_replaces_deleted_visits_in_open_and_closed_tabs() {
        let mut tabs = TestTabs::default();
        tabs.open(TestRoute::Detail(42));
        tabs.open_kept(TestRoute::Detail(99));
        let closed_id = tabs.active_id();
        tabs.close_tabs(&[closed_id]);

        tabs.redirect_deleted(|route| matches!(route, TestRoute::Detail(_)));
        assert_eq!(tabs.active(), &TestRoute::Resources);
        assert!(tabs.reopen_closed());
        assert_eq!(tabs.active(), &TestRoute::Resources);
    }

    #[test]
    fn split_defaults_apply_to_links_and_dragged_tabs_without_overwriting_existing_panes() {
        let mut tabs = TestTabs::default();
        let left = tabs.active_pane();
        let notebook = tabs.open_in_split(TestRoute::Notebooks, left, PortalSplitSide::Right);
        let right = tabs.active_pane();
        assert_ne!(left, right);
        assert_eq!(tabs.pane_active(right), Some(notebook));
        assert_eq!(tabs.pane_tabs_rail(right), SidebarState::icons_only());
        assert_eq!(tabs.pane_main_navigation(right), SidebarState::icons_only());
        assert_eq!(
            tabs.pane_resource_navigation(right),
            SidebarState::icons_only()
        );

        tabs.navigation.browser_tabs = SidebarPresentation::Collapsed;
        tabs.navigation.main_navigation = SidebarPresentation::Shown;
        let logs = tabs.open_background(TestRoute::Logs);
        tabs.split_tabs(&[logs], left, PortalSplitSide::Bottom);
        let below = tabs.active_pane();
        assert!(tabs.pane_tabs_rail(below).collapsed_vertically);
        assert_eq!(tabs.pane_main_navigation(below), SidebarState::expanded());
        assert_eq!(
            tabs.pane_resource_navigation(below),
            SidebarState::icons_only()
        );
        tabs.navigation.resource_navigation = SidebarPresentation::Collapsed;
        tabs.open_in_split(TestRoute::Resources, right, PortalSplitSide::Right);
        assert!(
            tabs.pane_resource_navigation(tabs.active_pane())
                .collapsed_vertically
        );
        assert_eq!(tabs.pane_tabs_rail(left), SidebarState::expanded());
        assert_eq!(
            tabs.pane_resource_navigation(left),
            SidebarState::expanded()
        );
        assert_eq!(tabs.pane_main_navigation(right), SidebarState::icons_only());
        assert_eq!(
            tabs.pane_resource_navigation(right),
            SidebarState::icons_only()
        );
        tabs.move_tabs_to_pane(&[logs], right);
        assert_eq!(tabs.pane_tabs_rail(right), SidebarState::icons_only());
    }

    #[test]
    fn open_in_new_window_spawns_secondary_window_at_drop_position() {
        let mut tabs = TestTabs::default();
        assert_eq!(tabs.windows().len(), 1);
        let nav_window = tabs.open_in_new_window(
            TestRoute::Resources,
            Some(Pos2::new(-640.0, 120.0)),
            Vec2::new(900.0, 620.0),
        );
        assert_eq!(tabs.windows().len(), 2);
        assert_eq!(tabs.active_window(), nav_window);
        assert_eq!(tabs.active(), &TestRoute::Resources);
        assert_eq!(
            tabs.window(nav_window).unwrap().initial_position,
            Some(Pos2::new(-640.0, 120.0))
        );
    }
}
