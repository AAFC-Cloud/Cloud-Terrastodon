use crate::AgentShellCommand;
use crate::ReadCommand;
use crate::shell_text::project_text;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use eyre::Result;
use facet::Facet;
use teamy_cancellation::CancellationScope;

#[derive(Clone, Facet)]
pub struct SubstringCommand {
    /// Number of Unicode scalar values to skip. Defaults to zero.
    #[facet(figue::named, default)]
    pub start: usize,
    /// Maximum number of Unicode scalar values to return. Omit to take the rest.
    #[facet(figue::named)]
    pub length: Option<usize>,
}

impl SubstringCommand {
    pub(crate) fn prepare(&self) -> Result<(&'static AgentShellCommand, String, bool)> {
        let command = AgentShellCommand::for_args(self)?;
        let mut invocation = format!("{} --start {}", command.name, self.start);
        if let Some(length) = self.length {
            invocation.push_str(&format!(" --length {length}"));
        }
        Ok((command, invocation, false))
    }

    pub(crate) fn invoke_with_executor(
        &self,
        input: Option<CliOutput>,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<CliOutput> {
        if input.as_ref().and_then(CliOutput::live_handle).is_some() {
            return ReadCommand {
                char_start: Some(self.start),
                char_length: self.length,
                ..Default::default()
            }
            .invoke(input, executor);
        }
        self.invoke(input, executor.cancellation())
    }
    pub(crate) fn invoke(
        &self,
        input: Option<CliOutput>,
        scope: &CancellationScope,
    ) -> Result<CliOutput> {
        project_text(input, "substring", |text| {
            let mut output = String::new();
            if self.start >= text.len() || self.length == Some(0) {
                return Ok(output);
            }
            let end = self
                .length
                .map_or(text.len(), |n| self.start.saturating_add(n));
            for (i, ch) in text.chars().take(end).enumerate() {
                scope.bail_if_cancelled()?;
                if i >= self.start {
                    output.push(ch);
                }
            }
            Ok(output)
        })
    }
}

cloud_terrastodon_registry::register_agent_command!(SubstringCommand, ask_by_default: false, effects = []);

#[cfg(test)]
mod tests {
    use super::*;
    use facet_value::Value;
    use teamy_cancellation::CancellationToken;

    #[test]
    fn clips_dynamic_text_at_character_boundaries() -> Result<()> {
        CancellationToken::new().with_scope(|scope| {
            for (start, length, expected) in [
                (0, Some(0), ""),
                (1, None, "é\n"),
                (1, Some(usize::MAX), "é\n"),
                (3, Some(1), ""),
                (usize::MAX, Some(1), ""),
            ] {
                let text = CliOutput::facet(Value::from("🌱é\n"));
                let output = SubstringCommand { start, length }.invoke(Some(text), &scope)?;
                assert_eq!(output.peek_facet().unwrap().as_str(), Some(expected));
            }
            Ok(())
        })
    }
}
