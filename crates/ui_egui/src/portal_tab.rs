use crate::portal_page::PortalPage;
use crate::portal_tab_id::PortalTabId;
use crate::portal_tab_target::PortalTabTarget;
use cloud_terrastodon_execution::CallerPrincipal;
use cloud_terrastodon_shell::PaneSemanticsSnapshot;
use cloud_terrastodon_shell::PortalTabUiState;
use cloud_terrastodon_shell::SemanticActionKind;
use cloud_terrastodon_shell::SemanticNode;
use cloud_terrastodon_shell::SemanticRole;
use cloud_terrastodon_ui_shell::portal_route::PortalRoute;
use cloud_terrastodon_ui_shell::portal_tab_metadata::PortalTabMetadata;
use cloud_terrastodon_ui_shell::shell_theme_id::ShellThemeId;
use cloud_terrastodon_ui_shell::shell_theme_route::ShellThemeRoute;
use cloud_terrastodon_ui_shell::shell_theme_section::ShellThemeSection;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;

pub(crate) type PortalTab =
    cloud_terrastodon_ui_shell::portal_tab::PortalTab<PortalTabTarget, PortalTabUiState>;

impl PortalRoute for PortalTabTarget {
    fn home() -> Self {
        Self::Page(PortalPage::Home)
    }

    fn fallback_after_delete(&self) -> Self {
        Self::Page(self.page())
    }
}

impl ShellThemeRoute for PortalTabTarget {
    fn themes_inventory_route() -> Self {
        Self::Page(PortalPage::Theme)
    }

    fn theme_detail_route(id: ShellThemeId, section: ShellThemeSection) -> Self {
        Self::ThemeResource {
            theme_id: id,
            section,
        }
    }
}

impl PortalTabMetadata<PortalTabTarget> for PortalTabUiState {
    fn reset_for(&mut self, id: PortalTabId, route: &PortalTabTarget) {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let mut state = PortalTabUiState {
            tab_id: id.0,
            generation: NEXT.fetch_add(1, Ordering::Relaxed),
            title: route.title().into_owned(),
            ..Default::default()
        };
        if let PortalTabTarget::Operation { address, .. } = route {
            state.table = address.table.clone();
            state.address = address.to_string();
        } else {
            state.address = state.title.clone();
        }
        *self = state;
    }
}

pub(crate) trait PortalTabCloudExt {
    /// A window capability establishes access, but conveys no chat or disclosure grants.
    fn inspect(&self, active: bool, caller: &CallerPrincipal) -> PortalTabUiState;
}

impl PortalTabCloudExt for PortalTab {
    fn inspect(&self, active: bool, caller: &CallerPrincipal) -> PortalTabUiState {
        if !matches!(caller, CallerPrincipal::Human)
            && matches!(self.target(), PortalTabTarget::Page(PortalPage::Favorites))
        {
            // The library, search, selection and any pending edit are private.
            // A tab grant must never project the manager's semantic controls.
            return PortalTabUiState {
                tab_id: self.id.0,
                is_active: active,
                ..Default::default()
            };
        }
        let mut state = self.meta.clone();
        state.is_active = active;
        let mut root = SemanticNode::guest("pane", SemanticRole::Pane, &state.title);
        root.actions.push(SemanticActionKind::Scroll);
        let mut nodes = vec![root];
        if let Some(tree) = &state.semantics {
            nodes.extend(tree.nodes.iter().skip(1).cloned());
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
}
#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_execution::ExecutionOrigin;

    #[test]
    fn favorites_manager_keeps_even_guest_nodes_out_of_window_grants() {
        let mut tab = PortalTab::new(
            PortalTabId(17),
            PortalTabTarget::Page(PortalPage::Favorites),
            false,
        );
        tab.meta.selected_ids.push("private-selection".to_owned());
        let mut tree = tab
            .inspect(true, &CallerPrincipal::Human)
            .semantics
            .unwrap();
        tree.nodes.push(SemanticNode::guest(
            "label",
            SemanticRole::Pane,
            "private-name",
        ));
        tab.meta.semantics = Some(tree);
        for caller in [
            CallerPrincipal::AnonymousAgent,
            CallerPrincipal::NotebookCell {
                notebook_id: "book".into(),
                cell_id: "cell".into(),
                origin: ExecutionOrigin::User,
                chat_id: None,
            },
        ] {
            let inspected = tab.inspect(true, &caller);
            assert!(inspected.semantics.is_none());
            assert!(inspected.selected_ids.is_empty());
            assert!(inspected.title.is_empty());
            assert_eq!(inspected.tab_id, 17);
        }
        assert_eq!(
            tab.inspect(true, &CallerPrincipal::Human).selected_ids,
            ["private-selection"]
        );
    }
}
