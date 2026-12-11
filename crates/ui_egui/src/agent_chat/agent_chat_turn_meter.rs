use crate::format_token_count::format_token_count;
use std::time::Duration;
use std::time::Instant;

/// Freehand-style one-line per-turn telemetry meter appended to Agent tool outputs.
#[derive(Debug, Clone)]
pub(super) struct AgentChatTurnMeter {
    pub turn_index: u32,
    pub started_at: Instant,
    pub enabled: bool,
}

impl AgentChatTurnMeter {
    pub fn new(turn_index: u32, enabled: bool) -> Self {
        Self {
            turn_index,
            started_at: Instant::now(),
            enabled,
        }
    }

    pub fn format_line(
        &self,
        used_tokens: u64,
        context_window: Option<u64>,
        elapsed: Duration,
    ) -> Option<String> {
        if !self.enabled {
            return None;
        }
        let context = match context_window {
            Some(window) => format!(
                "{}/{} tok",
                format_token_count(used_tokens),
                format_token_count(window)
            ),
            None => format!("{} tok", format_token_count(used_tokens)),
        };
        let elapsed_secs = elapsed.as_secs_f64();
        let elapsed_str = if elapsed_secs < 1.0 {
            format!("{}ms", elapsed.as_millis())
        } else {
            format!("{elapsed_secs:.1}s")
        };
        Some(format!(
            "[turn {} | context {context} | elapsed {elapsed_str}]",
            self.turn_index
        ))
    }

    pub fn append_to_reply(
        &self,
        mut reply: String,
        used_tokens: u64,
        context_window: Option<u64>,
    ) -> String {
        if let Some(line) = self.format_line(used_tokens, context_window, self.started_at.elapsed())
            && !reply.is_empty()
        {
            reply.push('\n');
            reply.push_str(&line);
        }
        reply
    }
}

#[cfg(test)]
mod tests {
    use super::AgentChatTurnMeter;
    use std::time::Duration;

    #[test]
    fn formats_concise_turn_meter_when_enabled_and_omits_when_disabled() {
        let enabled = AgentChatTurnMeter::new(3, true);
        let line = enabled
            .format_line(14_200, Some(32_768), Duration::from_millis(1_850))
            .expect("enabled meter should emit line");
        assert!(line.contains("turn 3"), "{line}");
        assert!(line.contains("tok"), "{line}");
        assert!(line.contains("elapsed 1.9s") || line.contains("elapsed 1.8s"), "{line}");

        let disabled = AgentChatTurnMeter::new(3, false);
        assert!(disabled.format_line(1_000, Some(8_192), Duration::from_secs(1)).is_none());
    }
}
