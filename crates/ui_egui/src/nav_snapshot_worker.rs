use crate::background_load::{launch, receive};
use crate::portal_navigation::NAVIGATION_PAGES;
use cloud_terrastodon_mods::Snapshot;
use cloud_terrastodon_shell::{
    NavEntryPresentation, NavEntrySnapshot, NavEntrySource, NavEntrySpec, OperationAddress,
};
use eframe::egui::Ui;
use eyre::Result;
use std::sync::{Arc, mpsc};

/// Only immutable catalogue data crosses into evaluation. No executor, store or provider.
#[derive(Default)]
pub(crate) struct NavSnapshotWorker {
    source: Option<Arc<Snapshot>>,
    pins: Vec<(String, OperationAddress)>,
    pending: Option<mpsc::Receiver<Result<Arc<Vec<NavEntrySnapshot>>>>>,
    pub current: Arc<Vec<NavEntrySnapshot>>,
}
impl NavSnapshotWorker {
    pub fn update(
        &mut self,
        ui: &Ui,
        catalogue: Option<Arc<Snapshot>>,
        pins: Vec<(String, OperationAddress)>,
    ) {
        if self.pins != pins
            || match (&self.source, &catalogue) {
                (Some(a), Some(b)) => !Arc::ptr_eq(a, b),
                (None, None) => false,
                _ => true,
            }
        {
            self.source = catalogue.clone();
            self.pins = pins.clone();
            self.pending = Some(launch(ui, move || {
                Ok(Arc::new(Self::evaluate(catalogue.as_deref(), pins)))
            }));
        }
        if let Some(Ok(snapshot)) = receive(&mut self.pending) {
            self.current = snapshot
        }
    }
    /// Deliberately closed interpreter: no shell dispatch, variables, authorization
    /// prompts or provider resolution are available to a chrome expression.
    fn project(mut entry: NavEntrySpec, catalogue: Option<&Snapshot>) -> NavEntrySnapshot {
        let diagnostic = match entry.badge_expression.as_deref() {
            None => None,
            Some("mods active | count") => {
                if let Some(snapshot) = catalogue {
                    entry.presentation.badge = Some(snapshot.active().count().to_string());
                    None
                } else {
                    Some("Waiting for cached catalogue".into())
                }
            }
            Some(_) => Some("Unsupported local badge expression".into()),
        };
        NavEntrySnapshot { entry, diagnostic }
    }
    fn evaluate(
        catalogue: Option<&Snapshot>,
        pins: Vec<(String, OperationAddress)>,
    ) -> Vec<NavEntrySnapshot> {
        let mut entries = vec![];
        let mut push =
            |key: String, source, icon: String, label: String, address, badge_expression| {
                let entry = NavEntrySpec {
                    badge_expression,
                    key,
                    source,
                    address,
                    presentation: NavEntryPresentation {
                        label,
                        icon,
                        badge: None,
                        visible: true,
                    },
                };
                entries.push(Self::project(entry, catalogue));
            };
        for (page, key) in NAVIGATION_PAGES {
            let badge = if key == "mods" {
                Some("mods active | count".into())
            } else {
                None
            };
            push(
                key.into(),
                NavEntrySource::BuiltIn,
                key.into(),
                page.title().into(),
                None,
                badge,
            );
        }
        for (key, address) in pins {
            push(
                key,
                NavEntrySource::UserPinned,
                "★".into(),
                address.operation(),
                Some(address),
                None,
            )
        }
        if let Some(snapshot) = catalogue {
            for (key, icon, label, address) in OperationAddress::destinations(snapshot) {
                let mod_key = key.split('/').next().unwrap_or_default().to_owned();
                push(
                    key,
                    NavEntrySource::ModContributed { mod_key },
                    icon,
                    label,
                    Some(address),
                    None,
                );
            }
        }
        entries
    }
}
#[test]
fn local_frames() {
    let ctx = eframe::egui::Context::default();
    let cached = Arc::new(NavSnapshotWorker::evaluate(None, vec![]));
    let mut worker = NavSnapshotWorker {
        current: cached.clone(),
        ..Default::default()
    };
    for _ in 0..4 {
        let mut frame = ctx.run_ui(Default::default(), |ui| {
            worker.update(ui, None, vec![]);
            assert!(Arc::ptr_eq(&cached, &worker.current));
            assert!(worker.pending.is_none());
        });
        frame.textures_delta.clear();
    }
}
