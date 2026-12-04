use crate::AgentShellCommand;
use crate::shell_pipeline_shape::ShellPipelineShape;
use crate::standalone_shell_from_html_cli::StandaloneShellFromHtmlArgs;
use crate::standalone_shell_from_json_cli::StandaloneShellFromJsonArgs;
use crate::standalone_shell_from_string_cli::StandaloneShellFromStringArgs;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use facet::Facet;
use teamy_cancellation::CancellationScope;

/// Convert the preceding value from a source format.
#[derive(Facet)]
pub struct StandaloneShellFromArgs {
    #[facet(figue::subcommand)]
    pub command: StandaloneShellFromCommand,
}

#[derive(Facet)]
#[repr(u8)]
pub enum StandaloneShellFromCommand {
    /// Extract plain text and line breaks from an HTML fragment.
    Html(StandaloneShellFromHtmlArgs),
    /// Decode JSON into a structured value. Use `from json as <type>` for a registered Facet type.
    Json(StandaloneShellFromJsonArgs),
    /// Parse the preceding string into a registered Facet type.
    String(StandaloneShellFromStringArgs),
}

impl StandaloneShellFromArgs {
    pub(crate) fn static_output_shape(&self) -> Result<Option<ShellPipelineShape>> {
        match &self.command {
            StandaloneShellFromCommand::Html(_) => Ok(None),
            StandaloneShellFromCommand::Json(args) => args.static_output_shape().map(Some),
            StandaloneShellFromCommand::String(args) => args.static_output_shape().map(Some),
        }
    }

    pub(crate) fn prepare(&self) -> Result<(&'static AgentShellCommand, String, bool)> {
        match &self.command {
            StandaloneShellFromCommand::Html(args) => args.prepare(),
            StandaloneShellFromCommand::Json(args) => args.prepare(),
            StandaloneShellFromCommand::String(args) => args.prepare(),
        }
    }

    pub(crate) fn invoke(
        self,
        input: Option<CliOutput>,
        scope: &CancellationScope,
    ) -> Result<CliOutput> {
        match self.command {
            StandaloneShellFromCommand::Html(args) => args.invoke(input, scope),
            StandaloneShellFromCommand::Json(args) => args.invoke(input, scope),
            StandaloneShellFromCommand::String(args) => args.invoke(input, scope),
        }
    }
}
