use crate::AgentShellCommand;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_app::html_fragment_to_text;
use eyre::Result;
use eyre::eyre;
use facet::Facet;
use teamy_cancellation::CancellationScope;

/// Convert HTML text into plain text without loading its embedded content.
#[derive(Facet)]
pub struct StandaloneShellFromHtmlArgs {}

impl StandaloneShellFromHtmlArgs {
    pub(crate) fn prepare(&self) -> Result<(&'static AgentShellCommand, String, bool)> {
        let command = AgentShellCommand::for_args(self)?;
        Ok((command, command.name.clone(), false))
    }

    pub(crate) fn invoke(
        self,
        input: Option<CliOutput>,
        scope: &CancellationScope,
    ) -> Result<CliOutput> {
        let input =
            input.ok_or_else(|| eyre!("from html requires text from a previous command"))?;
        input.project_facet(|value| {
            let value = value.innermost_peek();
            let html = value
                .as_str()
                .or_else(|| value.into_dynamic_value().ok()?.as_str())
                .ok_or_else(|| eyre!("from html requires text, found {}", value.shape()))?;
            html_fragment_to_text(html, scope)
        })
    }
}

cloud_terrastodon_registry::register_agent_command!(
    StandaloneShellFromHtmlArgs,
    ask_by_default: false,
    effects = [],
);
