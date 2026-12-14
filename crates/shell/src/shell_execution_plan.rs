use crate::AgentShellStage;
use crate::CloudTerrastodonPreparedShellExpression;
use crate::ShellToolResults;
use crate::shell_pipeline_source::ShellPipelineSource;
use crate::shell_stage_command::ShellStageCommand;
use cloud_terrastodon_auth_cli::AgentAccountSignIn;
use cloud_terrastodon_auth_cli::NotebookAccountSignIn;
use eyre::Result;

/// The work left after shell preparation and review.
pub(crate) enum ShellExecutionPlan {
    AgentAccountSignIn(AgentAccountSignIn),
    NotebookAccountSignIn(NotebookAccountSignIn),
    Pipeline {
        /// Corresponds to the last `commands.len()` entries in the first `stage_count` approval stages.
        commands: Vec<ShellStageCommand>,
        output_shape: Option<crate::ShellPipelineShape>,
        /// Number of stages belonging to this first statement in the parent's `stages` slice.
        stage_count: usize,
        tool_results: Option<ShellToolResults>,
        admit: Option<fn(&AgentShellStage) -> Result<()>>,
        source: ShellPipelineSource,
        /// Subsequent `;`-separated statements prepared in sequence.
        following: Vec<CloudTerrastodonPreparedShellExpression>,
    },
}
