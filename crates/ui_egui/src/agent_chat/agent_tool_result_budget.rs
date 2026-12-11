use super::agent_chat_turn_meter::AgentChatTurnMeter;
use cloud_terrastodon_shell::AgentChatSettings;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;

/// A conservative allowance for tool JSON added between model responses, plus
/// optional Freehand-style per-turn meter formatting.
pub(super) struct AgentToolResultBudget {
    context_window: Option<u64>,
    max_result_bytes: usize,
    unknown_context_bytes: usize,
    used_tokens: AtomicU64,
    turn_meter: Option<AgentChatTurnMeter>,
}

impl AgentToolResultBudget {
    pub fn new(context_window: Option<u64>, settings: AgentChatSettings) -> Self {
        Self {
            context_window,
            max_result_bytes: settings.max_result_bytes,
            unknown_context_bytes: settings.unknown_context_bytes,
            used_tokens: AtomicU64::new(0),
            turn_meter: None,
        }
    }

    pub fn with_turn_meter(mut self, meter: AgentChatTurnMeter) -> Self {
        self.turn_meter = Some(meter);
        self
    }

    pub fn append_turn_meter(&self, reply: String) -> String {
        let Some(meter) = &self.turn_meter else {
            return reply;
        };
        let used = self.used_tokens.load(Ordering::Relaxed);
        meter.append_to_reply(reply, used, self.context_window)
    }

    pub fn observe_response(&self, used_tokens: Option<u64>) {
        let used = self.context_window.map_or(Some(0), |_| used_tokens);
        if let Some(used) = used {
            self.used_tokens.store(used, Ordering::Relaxed);
        }
    }

    pub fn available_bytes(&self) -> usize {
        let used = self.used_tokens.load(Ordering::Relaxed);
        let available = match self.context_window {
            // Count one token per JSON byte and leave a quarter of the window
            // for role framing, the next reply, and tool errors.
            Some(window) => window.saturating_sub(used.saturating_add(window / 4)),
            None => (self.unknown_context_bytes as u64).saturating_sub(used),
        };
        available.min(self.max_result_bytes as u64) as usize
    }

    pub fn record_shared_bytes(&self, bytes: usize) {
        self.used_tokens.fetch_add(bytes as u64, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shares_remaining_allowance_across_results_until_next_model_response() {
        let budget = AgentToolResultBudget::new(Some(4096), AgentChatSettings::default());
        budget.observe_response(Some(2500));
        assert_eq!(budget.available_bytes(), 572);
        budget.record_shared_bytes(512);
        assert_eq!(budget.available_bytes(), 60);
        budget.observe_response(Some(3300));
        assert_eq!(budget.available_bytes(), 0);
    }

    #[test]
    fn applies_the_per_result_limit_and_shares_the_unknown_context_allowance() {
        let settings = AgentChatSettings {
            max_result_bytes: 600,
            unknown_context_bytes: 1000,
            ..AgentChatSettings::default()
        };
        let budget = AgentToolResultBudget::new(None, settings);
        assert_eq!(budget.available_bytes(), 600);
        budget.record_shared_bytes(600);
        assert_eq!(budget.available_bytes(), 400);
        budget.observe_response(None);
        assert_eq!(budget.available_bytes(), 600);

        let budget = AgentToolResultBudget::new(Some(4096), settings);
        assert_eq!(budget.available_bytes(), 600);
        budget.observe_response(Some(2500));
        assert_eq!(budget.available_bytes(), 572);
    }
}
