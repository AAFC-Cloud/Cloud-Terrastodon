use crate::portal_pane_id::PortalPaneId;
use crate::portal_route::PortalRoute;
use crate::portal_tab_group_id::PortalTabGroupId;
use crate::portal_tab_id::PortalTabId;
use crate::portal_tab_metadata::PortalTabMetadata;

const MAX_VISITS: usize = 64;

/// A tab's visit history, active destination, metadata, and preview replacement policy.
#[derive(Clone, Debug)]
pub struct PortalTab<R, M = ()> {
    pub meta: M,
    visits: Vec<R>,
    position: usize,
    evicted_visits: usize,
    pub id: PortalTabId,
    pub pane: PortalPaneId,
    pub preview: bool,
    pub pinned: bool,
    pub group: Option<PortalTabGroupId>,
}

impl<R, M> PortalTab<R, M>
where
    R: PortalRoute,
    M: PortalTabMetadata<R>,
{
    #[must_use]
    pub fn new(id: PortalTabId, target: R, preview: bool) -> Self {
        let mut tab = Self {
            meta: M::default(),
            visits: vec![target],
            position: 0,
            evicted_visits: 0,
            id,
            pane: PortalPaneId::default(),
            preview,
            pinned: false,
            group: None,
        };
        tab.reset_meta();
        tab
    }

    pub fn reset_meta(&mut self) {
        let target = &self.visits[self.position];
        self.meta.reset_for(self.id, target);
    }

    #[must_use]
    pub fn target(&self) -> &R {
        &self.visits[self.position]
    }

    #[must_use]
    pub fn history(&self) -> (&[R], usize) {
        (&self.visits, self.position)
    }

    /// Position for host-owned visit metadata. Evicting earlier history
    /// leaves the surviving entries at their original positions.
    #[must_use]
    pub fn history_position(&self) -> usize {
        self.evicted_visits + self.position
    }

    pub fn navigate(&mut self, target: R) -> bool {
        if self.target() == &target {
            return false;
        }
        self.visits.truncate(self.position + 1);
        if self.visits.len() == MAX_VISITS {
            self.visits.remove(0);
            self.evicted_visits += 1;
        }
        self.visits.push(target);
        self.position = self.visits.len() - 1;
        self.reset_meta();
        true
    }

    /// Replace any visit matched by `deleted` with [`PortalRoute::fallback_after_delete`],
    /// preserving back/forward navigation without returning to deleted resources.
    pub fn redirect_deleted(&mut self, deleted: &impl Fn(&R) -> bool) {
        let mut active = false;
        for (index, visit) in self.visits.iter_mut().enumerate() {
            if deleted(visit) {
                *visit = visit.fallback_after_delete();
                active |= self.position == index;
            }
        }
        if active {
            self.reset_meta();
        }
    }

    pub fn replace_current(&mut self, target: R) {
        self.visits[self.position] = target;
        self.reset_meta();
    }

    pub fn go_to(&mut self, position: usize) -> bool {
        if position >= self.visits.len() || position == self.position {
            return false;
        }
        self.position = position;
        self.reset_meta();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Debug, Eq, PartialEq)]
    enum TestRoute {
        Home,
        Item(String),
    }

    impl PortalRoute for TestRoute {
        fn home() -> Self {
            Self::Home
        }
    }

    #[test]
    fn history_evicts_oldest_visits_at_capacity() {
        let mut tab =
            PortalTab::<TestRoute>::new(PortalTabId(0), TestRoute::Item("origin".to_owned()), true);
        for index in 0..MAX_VISITS {
            tab.navigate(TestRoute::Item(index.to_string()));
        }
        let (visits, position) = tab.history();
        assert_eq!(visits.len(), MAX_VISITS);
        assert_eq!(position, MAX_VISITS - 1);
        assert_eq!(visits.first(), Some(&TestRoute::Item("0".to_owned())));
        assert_eq!(tab.history_position(), MAX_VISITS);
        assert!(tab.go_to(0));
        assert_eq!(tab.history_position(), 1);
        assert!(tab.navigate(TestRoute::Home));
        assert_eq!(tab.history_position(), 2);
    }
}
