use crate::AGENT_CHAT_SYSTEM_PROMPT_TEMPLATE;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_app::OutputFormat;
use facet::Facet;

/// Print the Agent Chat system prompt template.
#[derive(Debug, Facet)]
pub struct AgentPromptTemplateArgs {}

impl AgentPromptTemplateArgs {
    pub(crate) fn invoke(self) -> CliOutput {
        CliOutput::facet_with_text(AGENT_CHAT_SYSTEM_PROMPT_TEMPLATE, |template, writer, _| {
            writeln!(writer, "{}", template.trim_end())?;
            Ok(())
        })
        .with_default_format(OutputFormat::Text)
    }
}
