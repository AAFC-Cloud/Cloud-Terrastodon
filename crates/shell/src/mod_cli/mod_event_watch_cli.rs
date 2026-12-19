use crate::ModEvent;
use crate::ModEventKind;
use crate::mod_store;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use facet::Shape;
use jiff::Timestamp;

/// Wait for a change to the local mod catalogue and return the actual changes.
///
/// The catalogue retains no event history, so a watch begins from the current
/// snapshot. `--after` excludes changes observed at or before that instant; pass
/// the timestamp of the last event you handled. Replay of earlier transitions is
/// not available because the underlying state has already been replaced.
#[derive(Debug, Clone, Facet)]
pub struct ModEventWatchArgs {
    /// Exclude changes observed at or before this instant.
    #[facet(figue::named, default)]
    pub after: Option<Timestamp>,
}

impl ModEventWatchArgs {
    pub(crate) async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        if let Some(after) = self.after {
            ensure!(
                after <= Timestamp::now(),
                "--after {after} is in the future"
            );
        }
        let after = self.after;
        let store = mod_store()?;
        let mut previous = store.snapshot()?.rows;
        loop {
            let events = crate::event_watch::wait_for_change_sync(executor.cancellation(), || {
                let current = store.snapshot()?.rows;
                if current == previous {
                    return Ok(None);
                }
                let timestamp = Timestamp::now();
                let changes = ModEventKind::changes(&previous, &current);
                previous = current;
                let events = changes
                    .into_iter()
                    .map(|kind| ModEvent { timestamp, kind })
                    .filter(|event| after.is_none_or(|after| event.timestamp > after))
                    .collect::<Vec<_>>();
                Ok((!events.is_empty()).then_some(events))
            })
            .await?;
            let output = CliOutput::facet(events);
            if !crate::shell_stream::emit_events(&output, executor.cancellation())? {
                return Ok(output);
            }
        }
    }

    pub(crate) fn static_source_shape(&self) -> &'static Shape {
        Vec::<ModEvent>::SHAPE
    }
}

cloud_terrastodon_registry::register_thing!(ModEventWatchArgs);
cloud_terrastodon_registry::register_agent_command!(
    ModEventWatchArgs,
    ask_by_default: true,
    effects = [Read],
    streams_rows = true,
    page_eligible = false,
);

#[cfg(test)]
mod tests {
    use crate::ModEventKind;
    use cloud_terrastodon_mods::InventoryRow;
    use jiff::Timestamp;

    fn row(key: &str, permitted: bool, selected: bool, active: bool) -> InventoryRow {
        InventoryRow {
            key: key.to_owned(),
            id: "cloud-terrastodon".to_owned(),
            provider: "cloud-terrastodon".to_owned(),
            version: "0.38.0".to_owned(),
            added_on: Timestamp::UNIX_EPOCH,
            origin: "built-in".to_owned(),
            present: true,
            permitted,
            selected,
            active,
            issue: None,
        }
    }

    #[test]
    fn comparison_reports_only_changed_catalogue_fields() {
        let previous = [row("cloud-terrastodon@a", false, false, false)];
        let current = [row("cloud-terrastodon@a", true, true, true)];
        assert_eq!(
            ModEventKind::changes(&previous, &current),
            [
                ModEventKind::PermitGranted {
                    key: "cloud-terrastodon@a".to_owned()
                },
                ModEventKind::Activated {
                    id: "cloud-terrastodon".to_owned(),
                    key: "cloud-terrastodon@a".to_owned()
                },
                ModEventKind::ActiveChanged {
                    id: "cloud-terrastodon".to_owned(),
                    key: "cloud-terrastodon@a".to_owned(),
                    active: true,
                    issue: None
                },
            ]
        );
        assert!(ModEventKind::changes(&current, &current).is_empty());
    }
}
