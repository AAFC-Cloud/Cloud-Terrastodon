use crate::ShellMappedEntry;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;
use facet_value::peek_to_value;

/// Require true, a nonempty list of true values or a map whose values are all true.
#[derive(Facet)]
pub struct AssertCommand {
    /// Describe the expectation to report if it fails.
    #[facet(figue::positional)]
    pub message: Option<String>,
}

impl AssertCommand {
    pub(crate) fn invoke(self, input: Option<CliOutput>) -> Result<CliOutput> {
        let input = input.ok_or_else(|| eyre!("Pipe a Boolean or Boolean list into assert"))?;
        input.project_facet(|value| {
            let passed = if let Ok(entries) = value.get::<Vec<ShellMappedEntry>>() {
                !entries.is_empty()
                    && entries
                        .iter()
                        .all(|entry| entry.value.as_bool() == Some(true))
            } else {
                let result = peek_to_value(value)?;
                result.as_bool() == Some(true)
                    || result.as_array().is_some_and(|rows| {
                        !rows.is_empty() && rows.iter().all(|row| row.as_bool() == Some(true))
                    })
            };
            ensure!(
                passed,
                "Assertion failed: {}",
                self.message
                    .as_deref()
                    .unwrap_or("expected true or a nonempty list of true values")
            );
            Ok(true)
        })
    }
}
cloud_terrastodon_registry::register_agent_command!(AssertCommand, ask_by_default: false, effects = []);
