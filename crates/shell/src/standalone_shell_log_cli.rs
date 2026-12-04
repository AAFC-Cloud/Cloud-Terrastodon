use crate::AgentShellCommand;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use tracing::Level;

/// A message emitted through the application subscriber.
#[derive(Facet)]
pub(crate) struct StandaloneShellLogArgs {
    /// Text to include in the log record.
    #[facet(figue::positional, default)]
    pub words: Vec<String>,
}

impl StandaloneShellLogArgs {
    pub fn prepare<T: Facet<'static>>(
        &self,
        args: &T,
    ) -> Result<(&'static AgentShellCommand, String, bool)> {
        let command = AgentShellCommand::for_args(args)?;
        Ok((
            command,
            format!("{} {:?}", command.name, self.message()?),
            false,
        ))
    }

    pub fn invoke(self, input: Option<CliOutput>, level: Level) -> Result<CliOutput> {
        let message = self.message()?;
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

    fn message(&self) -> Result<String> {
        ensure!(!self.words.is_empty(), "supply a message to log");
        Ok(self.words.join(" "))
    }
}
