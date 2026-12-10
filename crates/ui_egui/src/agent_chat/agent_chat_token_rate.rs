use crate::format_token_count::format_token_count;
use std::time::Duration;

/// Measured token throughput for one Agent Chat message or tool step.
///
/// Enforces a positive token count and a non-zero elapsed duration so rendered
/// rates are always finite and non-zero.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct AgentChatTokenRate {
    tokens: u64,
    duration: Duration,
    exact_tokens: bool,
}

impl AgentChatTokenRate {
    pub(super) fn from_ollama_eval(tokens: u64, duration: Duration) -> Option<Self> {
        Self::new(tokens, duration, true)
    }

    pub(super) fn from_estimated(tokens: u64, duration: Duration) -> Option<Self> {
        Self::new(tokens, duration, false)
    }

    fn new(tokens: u64, duration: Duration, exact_tokens: bool) -> Option<Self> {
        if tokens == 0 || duration.is_zero() {
            return None;
        }
        Some(Self {
            tokens,
            duration,
            exact_tokens,
        })
    }

    pub(super) fn exact_tokens(&self) -> bool {
        self.exact_tokens
    }

    pub(super) fn tokens_per_second(&self) -> f64 {
        self.tokens as f64 / self.duration.as_secs_f64()
    }

    pub(super) fn format_rate(&self) -> String {
        let rate = self.tokens_per_second();
        if rate >= 100.0 {
            format!("{} tok/s", format_token_count(rate.round() as u64))
        } else if rate >= 1.0 {
            format!("{rate:.1} tok/s")
        } else if rate >= 0.005 {
            format!("{rate:.2} tok/s")
        } else {
            "<0.01 tok/s".to_owned()
        }
    }

    pub(super) fn format_duration(&self) -> String {
        let secs = self.duration.as_secs_f64();
        if secs >= 60.0 {
            let total = self.duration.as_secs();
            let minutes = total / 60;
            let remainder = total % 60;
            format!("{minutes}m {remainder}s")
        } else if secs >= 1.0 {
            format!("{secs:.1}s")
        } else {
            format!("{}ms", self.duration.as_millis().max(1))
        }
    }

    pub(super) fn format_detail(&self, action: &str, suffix: Option<&str>) -> String {
        let prefix = if self.exact_tokens { "" } else { "≈" };
        let token_noun = if self.tokens == 1 { "token" } else { "tokens" };
        let mut detail = format!(
            "{action} {prefix}{} {token_noun} in {} ({})",
            format_token_count(self.tokens),
            self.format_duration(),
            self.format_rate(),
        );
        if let Some(suffix) = suffix {
            detail.push(' ');
            detail.push_str(suffix);
        }
        detail.push('.');
        detail
    }
}

#[cfg(test)]
mod tests {
    use super::AgentChatTokenRate;
    use std::time::Duration;

    #[test]
    fn rejects_zero_tokens_or_zero_duration() {
        assert_eq!(
            AgentChatTokenRate::from_estimated(0, Duration::from_secs(1)),
            None
        );
        assert_eq!(
            AgentChatTokenRate::from_ollama_eval(10, Duration::ZERO),
            None
        );
    }

    #[test]
    fn formats_slow_medium_and_fast_rates_cleanly() {
        let very_slow =
            AgentChatTokenRate::from_estimated(1, Duration::from_secs(300)).expect("valid");
        assert_eq!(very_slow.format_rate(), "<0.01 tok/s");
        assert_eq!(very_slow.format_duration(), "5m 0s");

        let slow = AgentChatTokenRate::from_estimated(1, Duration::from_secs(4)).expect("valid");
        assert_eq!(slow.format_rate(), "0.25 tok/s");
        assert_eq!(slow.format_duration(), "4.0s");

        let medium =
            AgentChatTokenRate::from_ollama_eval(192, Duration::from_secs(5)).expect("valid");
        assert_eq!(medium.format_rate(), "38.4 tok/s");
        assert_eq!(
            medium.format_detail("Ollama generated", None),
            "Ollama generated 192 tokens in 5.0s (38.4 tok/s)."
        );

        let fast =
            AgentChatTokenRate::from_estimated(25, Duration::from_millis(20)).expect("valid");
        assert_eq!(fast.format_rate(), "1,250 tok/s");
        assert_eq!(fast.format_duration(), "20ms");
        assert_eq!(
            fast.format_detail("Typed", Some("from first input to send")),
            "Typed ≈25 tokens in 20ms (1,250 tok/s) from first input to send."
        );
    }
}
