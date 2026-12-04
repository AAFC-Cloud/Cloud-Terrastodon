use crate::CloudTerrastodonStandaloneShellArgs;
use crate::ShellToolResults;
use crate::shell_pipeline_shape::ShellPipelineShape;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_app::OutputPresentation;
use cloud_terrastodon_auth_cli::AgentAccountSignIn;

/// The work left after shell preparation and review.
pub(crate) enum ShellExecutionPlan {
    AgentAccountSignIn(AgentAccountSignIn),
    Pipeline {
        // todo: head, tail format to make invalid state unrepresentable
        commands: Vec<CloudTerrastodonStandaloneShellArgs>,
        tool_results: Option<ShellToolResults>,
        input: Option<CliOutput>,
    },
    Describe {
        input: ShellPipelineShape,
        depth: usize,
        format: Option<OutputPresentation>,
    },
}
