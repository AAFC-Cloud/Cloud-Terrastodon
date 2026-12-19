use crate::AgentShellCommand;
use crate::hidden_log_denied::HiddenLogDenied;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_app::OutputFormat;
use eyre::Result;
use eyre::eyre;
use facet::Facet;
use teamy_cancellation::CancellationScope;
use tracing::Level;

/// A message emitted through the application subscriber.
#[derive(Facet)]
pub(crate) struct LogArgs {
    /// Text to log. Omit it to log the incoming pipeline value.
    #[facet(figue::positional, default)]
    pub words: Vec<String>,
}

impl LogArgs {
    pub fn prepare<T: Facet<'static>>(
        &self,
        args: &T,
    ) -> Result<(&'static AgentShellCommand, String, bool)> {
        let command = AgentShellCommand::for_args(args)?;
        let summary = if self.words.is_empty() {
            command.name.clone()
        } else {
            format!("{} {:?}", command.name, self.words.join(" "))
        };
        Ok((command, summary, false))
    }

    pub fn invoke(
        self,
        input: Option<CliOutput>,
        level: Level,
        scope: &CancellationScope,
    ) -> Result<CliOutput> {
        eyre::ensure!(
            !input
                .as_ref()
                .is_some_and(|v| v.provenance().has_hidden_content()),
            HiddenLogDenied
        );
        let message = if self.words.is_empty() {
            input
                .as_ref()
                .ok_or_else(|| eyre!("supply a message or pipeline input to log"))?
                .render(Some(OutputFormat::Text), false, scope)?
                .ok_or_else(|| eyre!("the pipeline input has no text to log"))?
        } else {
            self.words.join(" ")
        };
        match level {
            Level::TRACE => {
                tracing::trace!(target: "cloud_terrastodon_shell::message", "{message}")
            }
            Level::DEBUG => {
                tracing::debug!(target: "cloud_terrastodon_shell::message", "{message}")
            }
            Level::INFO => tracing::info!(target: "cloud_terrastodon_shell::message", "{message}"),
            Level::WARN => tracing::warn!(target: "cloud_terrastodon_shell::message", "{message}"),
            Level::ERROR => {
                tracing::error!(target: "cloud_terrastodon_shell::message", "{message}")
            }
        }
        Ok(input.unwrap_or_else(CliOutput::none))
    }
}
