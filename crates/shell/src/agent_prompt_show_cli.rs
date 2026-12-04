use crate::AgentPromptStore;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_app::OutputFormat;
use eyre::Result;
use facet::Facet;
use facet::Shape;

/// Show the system prompt template used for new Agent Chat threads.
#[derive(Debug, Facet)]
pub struct AgentPromptShowArgs {}

impl AgentPromptShowArgs {
    pub(crate) fn invoke(self, store: &AgentPromptStore) -> Result<CliOutput> {
        Ok(Self::output(store.load()?))
    }

    pub(crate) fn static_source_shape(&self) -> &'static Shape {
        String::SHAPE
    }

    pub(crate) fn output(prompt: String) -> CliOutput {
        CliOutput::facet_with_text(prompt, |prompt, writer, _| {
            write!(writer, "{prompt}")?;
            if !prompt.ends_with('\n') {
                writeln!(writer)?;
            }
            Ok(())
        })
        .with_default_format(OutputFormat::Text)
    }
}

cloud_terrastodon_registry::register_agent_command!(AgentPromptShowArgs, ask_by_default: false, effects = [Read]);
