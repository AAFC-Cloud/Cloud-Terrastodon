use crate::AgentShellStage;
use crate::CloudTerrastodonPreparedShellExpression;
use crate::ShellToolResults;
use crate::prepared_shell_call::PreparedShellCall;
use crate::shell_pipeline_source::ShellPipelineSource;
use cloud_terrastodon_auth_cli::AgentAccountSignIn;
use cloud_terrastodon_auth_cli::NotebookAccountSignIn;
use eyre::Result;

/// The work left after shell preparation and review.
pub(crate) enum ShellExecutionPlan {
    AgentAccountSignIn(AgentAccountSignIn),
    NotebookAccountSignIn(NotebookAccountSignIn),
    Pipeline {
        commands: Vec<PreparedShellCall>,
        output_shape: Option<crate::ShellPipelineShape>,
        tool_results: Option<ShellToolResults>,
        admit: Option<fn(&AgentShellStage) -> Result<()>>,
        source: ShellPipelineSource,
        /// Subsequent `;`-separated statements prepared in sequence.
        following: Vec<CloudTerrastodonPreparedShellExpression>,
    },
}
