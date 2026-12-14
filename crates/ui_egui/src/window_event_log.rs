use crate::portal_tabs::PortalTabs;
use cloud_terrastodon_shell::WindowEvent;
use cloud_terrastodon_shell::WindowEventKind;
use std::collections::BTreeMap;

/// Retained tab changes for the window event subscription.
///
/// The log is derived from the visible tab state rather than from individual
/// mutation sites, so a new tab operation cannot silently omit its event.
#[derive(Default)]
pub(crate) struct WindowEventLog {
    events: Vec<WindowEvent>,
    tabs: BTreeMap<u64, String>,
    active: Option<u64>,
    initialized: bool,
}

impl WindowEventLog {
    /// Compare the current tab state with the previous observation.
    pub(crate) fn observe(&mut self, tabs: &PortalTabs) {
        let current = tabs
            .iter()
            .map(|(_, tab, _)| (tab.id.0, tab.target().title().into_owned()))
            .collect::<BTreeMap<_, _>>();
        let active = Some(tabs.active_id().0);
        if !self.initialized {
            self.initialized = true;
            self.tabs = current;
            self.active = active;
            return;
        }
        for kind in diff(&self.tabs, &current, self.active, active) {
            let sequence = self.events.last().map_or(1, |event| event.sequence + 1);
            self.events.push(WindowEvent { sequence, kind });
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

fn diff(
    previous: &BTreeMap<u64, String>,
    current: &BTreeMap<u64, String>,
    previous_active: Option<u64>,
    active: Option<u64>,
) -> Vec<WindowEventKind> {
    let mut changes = Vec::new();
    for (tab_id, target) in current {
        match previous.get(tab_id) {
            None => changes.push(WindowEventKind::TabOpened {
                tab_id: *tab_id,
                target: target.clone(),
            }),
            Some(old) if old != target => changes.push(WindowEventKind::NavigationChanged {
                tab_id: *tab_id,
                target: target.clone(),
            }),
            Some(_) => {}
        }
    }
    for (tab_id, target) in previous {
        if !current.contains_key(tab_id) {
            changes.push(WindowEventKind::TabClosed {
                tab_id: *tab_id,
                target: target.clone(),
            });
        }
    }
    if let Some(tab_id) = active
        && previous_active != active
        && let Some(target) = current.get(&tab_id)
    {
        changes.push(WindowEventKind::ActiveTabChanged {
            tab_id,
            target: target.clone(),
        });
    }
    changes
}

#[cfg(test)]
mod tests {
    use super::diff;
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
