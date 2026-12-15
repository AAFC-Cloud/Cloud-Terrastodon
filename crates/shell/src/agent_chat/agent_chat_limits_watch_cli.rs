use crate::AgentApprovalStore;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use eyre::ensure;
use facet::Facet;

/// Observe current and subsequent usage. Optionally emit only threshold crossings.
#[derive(Debug, Facet)]
pub struct AgentChatLimitsWatchArgs {
    /// Chat to observe.
    #[facet(figue::positional)]
    pub chat_id: crate::AgentChatThreadId,
    /// Start with the state at this revision. Defaults to the current state.
    #[facet(figue::named, default)]
    pub from_revision: Option<u64>,
    /// Emit when estimated usage reaches this percentage.
    #[facet(figue::named, default)]
    pub at_least: Option<u8>,
    /// Enable the next emission once estimated usage falls below this percentage.
    #[facet(figue::named, default)]
    pub rearm_below: Option<u8>,
}

impl AgentChatLimitsWatchArgs {
    pub(super) async fn invoke(
        self,
        rules: &AgentApprovalStore,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<CliOutput> {
        let store = rules.chats();
        let mut accept = threshold(self.at_least, self.rearm_below)?;
        let mut chat = store.at(self.chat_id, self.from_revision)?;
        let mut batch = vec![None];
        loop {
            // Project every revision, including a fall and a second rise in one batch.
            let mut rows = Vec::new();
            for event in batch.drain(..) {
                if let Some(e) = event {
                    chat.apply(&e)?;
                }
                let usage = chat.usage_with_policy(None, &rules.load()?)?;
                if accept(usage.estimated_percent) {
                    rows.push(usage);
                }
            }
            if !rows.is_empty() {
                let out = CliOutput::facet(rows);
                if !crate::shell_stream::emit_events(&out, executor.cancellation())? {
                    return Ok(out);
                }
            }
            batch.extend(
                store
                    .watch(self.chat_id, chat.status.revision, executor)
                    .await?
                    .into_iter()
                    .map(Some),
            );
        }
    }
}

fn threshold(high: Option<u8>, low: Option<u8>) -> Result<impl FnMut(Option<u64>) -> bool> {
    let bounds = match (high, low) {
        (None, None) => None,
        (Some(h), l) => {
            let l = l.unwrap_or(h);
            ensure!(
                l > 0 && l <= h && h <= 100,
                "Expected 1 <= rearm-below <= at-least <= 100"
            );
            Some((u64::from(h), u64::from(l)))
        }
        _ => return Err(eyre::eyre!("--rearm-below requires --at-least")),
    };
    let mut armed = true;
    Ok(move |percent| {
        let Some((h, l)) = bounds else { return true };
        let Some(value) = percent else { return false };
        if value < l {
            armed = true;
        }
        let emit = armed && value >= h;
        if emit {
            armed = false;
        }
        emit
    })
}

cloud_terrastodon_registry::register_thing!(AgentChatLimitsWatchArgs);
cloud_terrastodon_registry::register_agent_command!(AgentChatLimitsWatchArgs, ask_by_default: true, effects = [Read]);

#[test]
fn chat_usage_crossings_rearm_only_below_reset() -> Result<()> {
    let mut emit = threshold(Some(80), Some(70))?;
    let observed = [75, 81, 85, 65, 82]
        .into_iter()
        .filter(|&v| emit(Some(v)))
        .collect::<Vec<_>>();
    assert_eq!(observed, [81, 82]);
    assert!(!emit(None));
    assert!(!emit(Some(70)));
    assert!(!emit(Some(80)));
    assert!(threshold(Some(60), Some(65)).is_err());
    assert!(threshold(None, None)?(None));
    Ok(())
}
