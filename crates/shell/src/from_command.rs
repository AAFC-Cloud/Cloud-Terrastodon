use crate::AgentShellCommand;
use crate::from_html_command::FromHtmlCommand;
use crate::from_json_command::FromJsonCommand;
use crate::from_string_command::FromStringCommand;
use crate::shell_pipeline_shape::ShellPipelineShape;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use facet::Facet;
use teamy_cancellation::CancellationScope;

/// Convert the preceding value from a source format.
#[derive(Clone, Facet)]
pub struct FromCommand {
    #[facet(figue::subcommand)]
    pub command: FromSubcommand,
}

#[derive(Clone, Facet)]
#[repr(u8)]
pub enum FromSubcommand {
    /// Extract plain text and line breaks from an HTML fragment.
    Html(FromHtmlCommand),
    /// Decode JSON into a structured value. Use `from json as <type>` for a registered Facet type.
    Json(FromJsonCommand),
    /// Parse the preceding string into a registered Facet type.
    String(FromStringCommand),
}

impl FromCommand {
    pub(crate) fn static_output_shape(&self) -> Result<Option<ShellPipelineShape>> {
        match &self.command {
            FromSubcommand::Html(_) => Ok(None),
            FromSubcommand::Json(args) => args.static_output_shape().map(Some),
            FromSubcommand::String(args) => args.static_output_shape().map(Some),
        }
    }

    pub(crate) fn prepare(&self) -> Result<(&'static AgentShellCommand, String, bool)> {
        match &self.command {
            FromSubcommand::Html(args) => args.prepare(),
            FromSubcommand::Json(args) => args.prepare(),
            FromSubcommand::String(args) => args.prepare(),
        }
    }

    pub(crate) fn invoke(
        self,
        input: Option<CliOutput>,
        scope: &CancellationScope,
    ) -> Result<CliOutput> {
        match self.command {
            FromSubcommand::Html(args) => args.invoke(input, scope),
            FromSubcommand::Json(args) => args.invoke(input, scope),
            FromSubcommand::String(args) => args.invoke(input, scope),
        }
    }
}
