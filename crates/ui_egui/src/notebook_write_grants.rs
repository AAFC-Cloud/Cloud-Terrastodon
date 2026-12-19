use crate::background_load::Loaded;
use crate::background_load::load_with_activity;
use crate::load_state::LoadState;
use crate::notebook_permissions_row::NotebookPermissionsRow;
use cloud_terrastodon_execution::OperationAuthorizationDecisionLog;
use cloud_terrastodon_shell::NotebookId;
use cloud_terrastodon_shell::NotebookSummary;
use eframe::egui::Id;
use eframe::egui::Ui;
use eyre::Result;
use eyre::WrapErr;
use jiff::Timestamp;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

/// Counts for the inventory, valid until the log changes or a write permit expires.
pub(crate) struct NotebookWriteGrants {
    pub counts: HashMap<NotebookId, usize>,
    log_revision: u64,
    next_expiry: Option<Timestamp>,
}

impl NotebookWriteGrants {
    pub fn load(
        ui: &mut Ui,
        key: Id,
        summaries: &[NotebookSummary],
        generation: u64,
        rules_generation: u64,
        log: OperationAuthorizationDecisionLog,
    ) -> Result<LoadState<Self>> {
        let mut version = key.with((generation, rules_generation));
        let mut ids = Vec::with_capacity(summaries.len());
        for summary in summaries {
            version = version.with((
                summary.id,
                &summary.human_profile_id,
                &summary.agent_profile_id,
            ));
            ids.push(summary.id);
        }
        let now = Timestamp::now();
        let expiry = ui
            .data(|data| data.get_temp::<Loaded<Self>>(key))
            .and_then(|(_, _, result)| result.ok())
            .and_then(|grants| grants.next_expiry);
        let interval = match expiry {
            Some(expiry) if expiry <= now => Duration::ZERO,
            expiry => {
                if let Some(expiry) = expiry {
                    ui.ctx()
                        .request_repaint_after(expiry.duration_since(now).unsigned_abs());
                }
                Duration::from_secs(1)
            }
        };
        load_with_activity::<Self>(ui, key, version.value(), interval, None, move |previous| {
            // revision() can reload the shared file, even when no scan is needed.
            let log_revision = log.revision();
            let now = Timestamp::now();
            if let Some(previous) = previous
                && previous.log_revision == log_revision
                && previous.next_expiry.is_none_or(|expiry| expiry > now)
            {
                return Ok(previous);
            }
            let mut counts = HashMap::with_capacity(ids.len());
            let mut next_expiry = None;
            for id in ids {
                let (count, expiry) =
                    NotebookPermissionsRow::count_active_write_grants(id, &log, now)
                        .wrap_err_with(|| {
                            format!("Could not count write grants for notebook {id}")
                        })?;
                counts.insert(id, count);
                if let Some(expiry) = expiry {
                    next_expiry =
                        Some(next_expiry.map_or(expiry, |current: Timestamp| current.min(expiry)));
                }
            }
            Ok(Arc::new(Self {
                counts,
                log_revision,
                next_expiry,
            }))
        })
    }
}
