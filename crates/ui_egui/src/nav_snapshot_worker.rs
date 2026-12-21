use crate::background_load::launch;
use crate::background_load::receive;
use crate::portal_navigation::NAVIGATION_PAGES;
use crate::portal_page::PortalPage;
use cloud_terrastodon_mods::Snapshot;
use cloud_terrastodon_shell::NavEntryPresentation;
use cloud_terrastodon_shell::NavEntrySnapshot;
use cloud_terrastodon_shell::NavEntrySource;
use cloud_terrastodon_shell::NavEntrySpec;
use cloud_terrastodon_shell::OperationAddress;
use eframe::egui::Ui;
use eyre::Result;
use std::sync::Arc;
use std::sync::mpsc;

/// Only immutable catalogue data crosses into evaluation. No executor, store or provider.
#[derive(Default)]
pub(crate) struct NavSnapshotWorker {
    source: Option<Arc<Snapshot>>,
    pins: Vec<(String, OperationAddress)>,
    pending: Option<mpsc::Receiver<Result<Arc<Vec<NavEntrySnapshot>>>>>,
    pub current: Arc<Vec<NavEntrySnapshot>>,
    pub error: Option<String>,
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
        match receive(&mut self.pending) {
            Some(Ok(snapshot)) => {
                self.current = snapshot;
                self.error = None;
            }
            Some(Err(error)) => {
                tracing::warn!(error = %format!("{error:#}"), "Could not refresh navigation");
                self.error = Some(format!("{error:#}"));
            }
            None => {}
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
        // Keep the cached Mods count available on the Shell rail. The entries
        // for the main rail retain their indices at the front of the snapshot.
        for (page, key) in NAVIGATION_PAGES
            .into_iter()
            .chain([(PortalPage::Mods, "mods")])
        {
            let badge = if key == "mods" {
                Some("mods active | count".into())
            } else {
                None
            };
            push(
                key.into(),
                NavEntrySource::BuiltIn,
                key.into(),
                page.main_navigation_title().into(),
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
#[tokio::test]
async fn pinned_navigation_refreshes_and_preserves_the_last_snapshot_on_failure() -> Result<()> {
    use eframe::egui::Context;
    use std::time::Duration;
    use tokio::task::yield_now;
    use tokio::time::timeout;

    let ctx = Context::default();
    let mut worker = NavSnapshotWorker::default();
    let address = "echo hello".parse::<OperationAddress>()?;
    let catalogue = Arc::new(Snapshot {
        catalogue: Default::default(),
        rows: vec![],
    });
    let frame = |worker: &mut NavSnapshotWorker| {
        ctx.run_ui(Default::default(), |ui| {
            worker.update(
                ui,
                Some(catalogue.clone()),
                vec![("greeting".into(), address.clone())],
            );
        })
        .textures_delta
        .clear();
    };
    timeout(Duration::from_secs(5), async {
        loop {
            frame(&mut worker);
            if worker.pending.is_none() {
                break;
            }
            yield_now().await;
        }
    })
    .await?;
    let cached = worker.current.clone();
    assert!(cached.iter().any(|item| {
        item.entry.key == "greeting" && item.entry.address.as_ref() == Some(&address)
    }));
    assert!(cached.iter().any(|item| {
        item.entry.key == "mods" && item.entry.presentation.badge.as_deref() == Some("0")
    }));
    frame(&mut worker);
    assert!(worker.pending.is_none());
    assert!(Arc::ptr_eq(&cached, &worker.current));

    let (sender, receiver) = mpsc::channel();
    worker.pending = Some(receiver);
    sender
        .send(Err(
            eyre::eyre!("catalogue unavailable").wrap_err("reading pins")
        ))
        .unwrap();
    for _ in 0..2 {
        frame(&mut worker);
        assert!(Arc::ptr_eq(&cached, &worker.current));
        assert!(
            worker
                .error
                .as_deref()
                .is_some_and(|text| text.contains("catalogue unavailable"))
        );
    }
    Ok(())
}
