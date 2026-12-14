use super::agent_chat_turn_meter::AgentChatTurnMeter;
use cloud_terrastodon_shell::AgentChatSettings;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;

/// A conservative token allowance for tool results added between model responses,
/// plus optional Freehand-style per-turn meter formatting.
pub(super) struct AgentToolResultBudget {
    context_window: Option<u64>,
    max_result_tokens: usize,
    unknown_context_tokens: usize,
    used_tokens: AtomicU64,
    turn_meter: Option<AgentChatTurnMeter>,
}

impl AgentToolResultBudget {
    pub fn new(context_window: Option<u64>, settings: AgentChatSettings) -> Self {
        Self {
            context_window,
            max_result_tokens: settings.max_result_tokens,
            unknown_context_tokens: settings.unknown_context_tokens,
            used_tokens: AtomicU64::new(0),
            turn_meter: None,
        }
    }

    pub fn with_max_result_tokens(mut self, max_result_tokens: usize) -> Self {
        self.max_result_tokens = max_result_tokens;
        self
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

    /// Tokens still available to the runner after the used prompt and a quarter
    /// of the window (up to 1,024 tokens) reserved for role framing, the next reply, and tool errors.
    pub fn runner_headroom_tokens(&self) -> u64 {
        let used = self.used_tokens.load(Ordering::Relaxed);
        match self.context_window {
            Some(window) => window.saturating_sub(used.saturating_add((window / 4).min(1024))),
            None => (self.unknown_context_tokens as u64).saturating_sub(used),
        }
    }

    /// The share allowance for one result, capped by an explicit `as --max-tokens`
    /// request when present.
    pub fn available_tokens(&self, requested_max_tokens: Option<u64>) -> u64 {
        let headroom = self.runner_headroom_tokens();
        let cap = requested_max_tokens.unwrap_or(self.max_result_tokens as u64);
        headroom.min(cap)
    }

    /// The byte budget corresponding to [`Self::available_tokens`], using the
    /// conservative one-token-per-four-bytes estimate.
    pub fn available_bytes(&self, requested_max_tokens: Option<u64>) -> usize {
        (self
            .available_tokens(requested_max_tokens)
            .saturating_mul(4))
        .min(usize::MAX as u64) as usize
    }

    pub fn record_shared_tokens(&self, tokens: u64) {
        self.used_tokens.fetch_add(tokens, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn near_full_large_window_still_accepts_a_small_result() {
        let budget = AgentToolResultBudget::new(Some(32768), AgentChatSettings::default());
        budget.observe_response(Some(30649));
        assert_eq!(budget.runner_headroom_tokens(), 1095);
        assert!(budget.available_tokens(None) >= 689);
        budget.record_shared_tokens(689);
        assert_eq!(budget.available_tokens(None), 406);
        budget.observe_response(Some(32000));
        assert_eq!(budget.available_tokens(None), 0);
    }

    #[test]
    fn shares_remaining_allowance_across_results_until_next_model_response() {
        let budget = AgentToolResultBudget::new(Some(4096), AgentChatSettings::default());
        budget.observe_response(Some(2500));
        // 4096 - (2500 + 1024) = 572 tokens of runner headroom.
        assert_eq!(budget.runner_headroom_tokens(), 572);
        assert_eq!(budget.available_tokens(None), 572);
        budget.record_shared_tokens(512);
        assert_eq!(budget.available_tokens(None), 60);
        budget.observe_response(Some(3300));
        assert_eq!(budget.available_tokens(None), 0);
    }

    #[test]
    fn applies_the_per_result_limit_and_shares_the_unknown_context_allowance() {
        let settings = AgentChatSettings {
            max_result_tokens: 600,
            unknown_context_tokens: 1000,
            ..AgentChatSettings::default()
        };
        let budget = AgentToolResultBudget::new(None, settings);
        assert_eq!(budget.available_tokens(None), 600);
        budget.record_shared_tokens(600);
        assert_eq!(budget.available_tokens(None), 400);
        budget.observe_response(None);
        assert_eq!(budget.available_tokens(None), 600);

        let budget = AgentToolResultBudget::new(Some(4096), settings);
        assert_eq!(budget.available_tokens(None), 600);
        budget.observe_response(Some(2500));
        assert_eq!(budget.available_tokens(None), 572);
    }

    #[test]
    fn requested_max_tokens_can_raise_or_lower_the_default_cap() {
        let budget = AgentToolResultBudget::new(Some(100_000), AgentChatSettings::default());
        assert_eq!(budget.available_tokens(None), 4_096);
        assert_eq!(budget.available_tokens(Some(50_000)), 50_000);
        assert_eq!(budget.available_tokens(Some(500)), 500);
        assert_eq!(budget.available_bytes(Some(500)), 2_000);
    }

    #[test]
    fn runner_headroom_clamps_the_requested_ceiling() {
        let budget = AgentToolResultBudget::new(Some(8_192), AgentChatSettings::default());
        budget.observe_response(Some(7_300));
        // 8192 - (7300 + 1024) = 0 remaining in the window.
        assert_eq!(budget.runner_headroom_tokens(), 0);
        assert_eq!(budget.available_tokens(Some(50_000)), 0);
        assert_eq!(
            budget.available_tokens(Some(50_000)),
            budget.runner_headroom_tokens().min(50_000)
        );
    }

    #[test]
    fn with_max_result_tokens_overrides_the_global_default() {
        let budget = AgentToolResultBudget::new(Some(100_000), AgentChatSettings::default())
            .with_max_result_tokens(12_000);
        assert_eq!(budget.available_tokens(None), 12_000);
    }
}
