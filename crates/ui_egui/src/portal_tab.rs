use crate::portal_pane_id::PortalPaneId;
use crate::portal_tab_group_id::PortalTabGroupId;
use crate::portal_tab_id::PortalTabId;
use crate::portal_tab_target::PortalTabTarget;
use cloud_terrastodon_execution::CallerPrincipal;
use cloud_terrastodon_shell::PaneSemanticsSnapshot;
use cloud_terrastodon_shell::PortalTabUiState;
use cloud_terrastodon_shell::SemanticActionKind;
use cloud_terrastodon_shell::SemanticNode;
use cloud_terrastodon_shell::SemanticRole;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;

const MAX_VISITS: usize = 64;

/// A tab's visits, active destination, and preview replacement policy.
#[derive(Clone)]
pub(crate) struct PortalTab {
    pub ui: PortalTabUiState,
    visits: Vec<PortalTabTarget>,
    position: usize,
    pub id: PortalTabId,
    pub pane: PortalPaneId,
    pub preview: bool,
    pub pinned: bool,
    pub group: Option<PortalTabGroupId>,
}

impl PortalTab {
    pub fn new(id: PortalTabId, target: PortalTabTarget, preview: bool) -> Self {
        let mut tab = Self {
            ui: Default::default(),
            visits: vec![target],
            position: 0,
            id,
            pane: PortalPaneId::default(),
            preview,
            pinned: false,
            group: None,
        };
        tab.reset_ui();
        tab
    }

    pub fn reset_ui(&mut self) {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let mut state = PortalTabUiState {
            tab_id: self.id.0,
            generation: NEXT.fetch_add(1, Ordering::Relaxed),
            title: self.target().title().into_owned(),
            ..Default::default()
        };
        if let PortalTabTarget::Operation { address, .. } = self.target() {
            state.table = address.table.clone();
            state.address = address.to_string()
        } else {
            state.address = state.title.clone()
        }
        self.ui = state;
    }
    /// A window capability establishes access, but conveys no chat or disclosure grants.
    pub fn inspect(&self, active: bool, caller: &CallerPrincipal) -> PortalTabUiState {
        let mut state = self.ui.clone();
        state.is_active = active;
        let mut root = SemanticNode::guest("pane", SemanticRole::Pane, &state.title);
        root.actions.push(SemanticActionKind::Scroll);
        let mut nodes = vec![root];
        if let Some(tree) = &state.semantics {
            nodes.extend(tree.nodes.iter().skip(1).cloned())
        }
        let tree = PaneSemanticsSnapshot {
            generation: state.generation,
            revision: state.revision,
            root: "pane".into(),
            focused: state.focused_node.clone(),
            nodes,
        };
        state.semantics = Some(tree.project_for_caller(caller, &Default::default()));
        if !caller.is_human() {
            state.title.clear();
            state.address.clear();
            state.table = Default::default();
            state.selected_ids.clear();
            state.hovered_node = None;
            state.focused_node = None;
            state.expanded_action_cells.clear();
        }
        state
    }
    pub fn target(&self) -> &PortalTabTarget {
        &self.visits[self.position]
    }

    pub fn history(&self) -> (&[PortalTabTarget], usize) {
        (&self.visits, self.position)
    }

    pub fn navigate(&mut self, target: PortalTabTarget) -> bool {
        if self.target() == &target {
            return false;
        }
        self.visits.truncate(self.position + 1);
        if self.visits.len() == MAX_VISITS {
            self.visits.remove(0);
        }
        self.visits.push(target);
        self.position = self.visits.len() - 1;
        self.reset_ui();
        true
    }

    /// Replace the displayed visit while preserving the back and forward history.
    /// Back and Forward must not return to deleted resources.
    pub fn redirect_deleted(&mut self, deleted: &impl Fn(&PortalTabTarget) -> bool) {
        let mut active = false;
        for (index, visit) in self.visits.iter_mut().enumerate() {
            if deleted(visit) {
                *visit = PortalTabTarget::Page(visit.page());
                active |= self.position == index;
            }
        }
        if active {
            self.reset_ui();
        }
    }

    pub fn replace_current(&mut self, target: PortalTabTarget) {
        self.visits[self.position] = target;
        self.reset_ui();
    }

    pub fn go_to(&mut self, position: usize) -> bool {
        if position >= self.visits.len() || position == self.position {
            return false;
        }
        self.position = position;
        self.reset_ui();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_evicts_oldest_visits_at_capacity() {
        let mut tab = PortalTab::new(
            PortalTabId(0),
            PortalTabTarget::LocalPath("origin".into()),
            true,
        );
        for index in 0..MAX_VISITS {
            tab.navigate(PortalTabTarget::LocalPath(index.to_string().into()));
        }
        let (visits, position) = tab.history();
        assert_eq!(visits.len(), MAX_VISITS);
        assert_eq!(position, MAX_VISITS - 1);
        assert_eq!(
            visits.first(),
            Some(&PortalTabTarget::LocalPath("0".into()))
        );
    }
}
