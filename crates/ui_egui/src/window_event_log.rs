use crate::portal_history::MAX_VISITS;
use crate::portal_tab_target::PortalTabTarget;
use crate::portal_tabs::PortalTabs;
use cloud_terrastodon_shell::WindowEvent;
use cloud_terrastodon_shell::WindowEventKind;
use std::collections::BTreeMap;
use std::collections::VecDeque;

/// Retained tab changes for the window event subscription.
///
/// The log is derived from the visible tab state rather than from individual
/// mutation sites, so a new tab operation cannot silently omit its event.
#[derive(Default)]
pub(crate) struct WindowEventLog {
    events: VecDeque<WindowEvent>,
    tabs: BTreeMap<u64, PortalTabTarget>,
    active: Option<u64>,
    initialized: bool,
}

impl WindowEventLog {
    /// Compare the current tab state with the previous observation.
    pub(crate) fn observe(&mut self, tabs: &PortalTabs) {
        let current = tabs
            .iter()
            .map(|(_, tab, _)| (tab.id.0, tab.target().clone()))
            .collect::<BTreeMap<_, _>>();
        let active = Some(tabs.active_id().0);
        if !self.initialized {
            self.initialized = true;
            self.tabs = current;
            self.active = active;
            return;
        }
        let mut changes = diff_targets(&self.tabs, &current, self.active, active, |target| {
            target.title().into_owned()
        });
        if self.active != active
            && let Some(previous) = self.active.and_then(|id| self.tabs.get(&id))
            && let Some(tab_id) = active
            && let Some(target) = current.get(&tab_id)
            && matches!((previous,target),(PortalTabTarget::Chat{id:a,..},PortalTabTarget::Chat{id:b,..}) if a!=b)
            && self.tabs.get(&tab_id) == Some(target)
        {
            changes.push(WindowEventKind::NavigationChanged {
                tab_id,
                target: target.title().into_owned(),
            });
        }
        for kind in changes {
            let sequence = self.events.back().map_or(1, |event| event.sequence + 1);
            // Match the portal's navigation history budget. Sequence numbers
            // stay monotonic so a subscriber can detect a gap after eviction.
            if self.events.len() == MAX_VISITS {
                self.events.pop_front();
            }
            self.events.push_back(WindowEvent { sequence, kind });
        }
        self.tabs = current;
        self.active = active;
    }

    pub(crate) fn after(&self, after: u64) -> Vec<WindowEvent> {
        self.events
            .iter()
            .filter(|event| event.sequence > after)
            .cloned()
            .collect()
    }
}

fn diff_targets<T: PartialEq>(
    previous: &BTreeMap<u64, T>,
    current: &BTreeMap<u64, T>,
    previous_active: Option<u64>,
    active: Option<u64>,
    title: impl Fn(&T) -> String,
) -> Vec<WindowEventKind> {
    let mut changes = Vec::new();
    for (tab_id, target) in current {
        match previous.get(tab_id) {
            None => changes.push(WindowEventKind::TabOpened {
                tab_id: *tab_id,
                target: title(target),
            }),
            Some(old) if old != target => changes.push(WindowEventKind::NavigationChanged {
                tab_id: *tab_id,
                target: title(target),
            }),
            Some(_) => {}
        }
    }
    for (tab_id, target) in previous {
        if !current.contains_key(tab_id) {
            changes.push(WindowEventKind::TabClosed {
                tab_id: *tab_id,
                target: title(target),
            });
        }
    }
    if let Some(tab_id) = active
        && previous_active != active
        && let Some(target) = current.get(&tab_id)
    {
        changes.push(WindowEventKind::ActiveTabChanged {
            tab_id,
            target: title(target),
        });
    }
    changes
}

#[cfg(test)]
mod tests {
    use super::*;
    fn diff(
        before: &BTreeMap<u64, String>,
        after: &BTreeMap<u64, String>,
        old: Option<u64>,
        new: Option<u64>,
    ) -> Vec<WindowEventKind> {
        diff_targets(before, after, old, new, Clone::clone)
    }
    #[test]
    fn evicting_old_events_does_not_reset_the_subscription_cursor() {
        use crate::portal_page::PortalPage;

        let mut tabs = PortalTabs::default();
        let mut log = WindowEventLog::default();
        log.observe(&tabs);
        for page in [PortalPage::Mods, PortalPage::Notebooks]
            .into_iter()
            .cycle()
            .take(MAX_VISITS + 2)
        {
            tabs.navigate_current(PortalTabTarget::Page(page));
            log.observe(&tabs);
        }
        let retained = log.after(0);
        assert_eq!(retained.len(), MAX_VISITS);
        let cursor = retained[retained.len() - 2].sequence;
        assert!(cursor > MAX_VISITS as u64);
        let tail = log.after(cursor);
        assert_eq!(tail.len(), 1);
        assert_eq!(tail[0].sequence, cursor + 1);
    }

    #[test]
    fn conversation_identity_changes_navigation_once() {
        let ctx = eframe::egui::Context::default();
        let mut tabs = PortalTabs::default();
        let mut log = WindowEventLog::default();
        let chat = || PortalTabTarget::Chat {
            id: cloud_terrastodon_shell::AgentChatThreadId::new(),
            view: crate::chat_view::ChatView::Conversation,
        };
        tabs.navigate_current(chat());
        let first = tabs.active_id();
        for frame in 0..6 {
            if frame == 1 {
                tabs.navigate_current(chat());
            }
            if frame == 2 {
                tabs.open_kept(chat());
            }
            if frame == 3 {
                tabs.select(tabs.index_of(first).unwrap());
            }
            ctx.run_ui(Default::default(), |_| log.observe(&tabs))
                .textures_delta
                .clear();
        }
        assert_eq!(
            log.after(0)
                .iter()
                .filter(|e| matches!(e.kind, WindowEventKind::NavigationChanged { .. }))
                .count(),
            2
        );
    }

    use cloud_terrastodon_shell::WindowEventKind;
    use std::collections::BTreeMap;

    #[test]
    fn comparison_reports_opened_navigated_active_and_closed_tabs_once() {
        let previous = BTreeMap::from([(1, "home".to_owned()), (2, "logs".to_owned())]);
        let current = BTreeMap::from([
            (1, "home".to_owned()),
            (2, "resources".to_owned()),
            (3, "about".to_owned()),
        ]);
        assert_eq!(
            diff(&previous, &current, Some(1), Some(3)),
            [
                WindowEventKind::NavigationChanged {
                    tab_id: 2,
                    target: "resources".to_owned()
                },
                WindowEventKind::TabOpened {
                    tab_id: 3,
                    target: "about".to_owned()
                },
                WindowEventKind::ActiveTabChanged {
                    tab_id: 3,
                    target: "about".to_owned()
                },
            ]
        );
        assert!(diff(&current, &current, Some(3), Some(3)).is_empty());
        assert_eq!(
            diff(&current, &BTreeMap::new(), Some(3), None),
            [
                WindowEventKind::TabClosed {
                    tab_id: 1,
                    target: "home".to_owned()
                },
                WindowEventKind::TabClosed {
                    tab_id: 2,
                    target: "resources".to_owned()
                },
                WindowEventKind::TabClosed {
                    tab_id: 3,
                    target: "about".to_owned()
                },
            ]
        );
    }
}
