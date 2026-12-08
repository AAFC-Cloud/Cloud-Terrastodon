use crate::AgentShellStage;
use crate::ShellToolResults;
use crate::shell_pipeline_source::ShellPipelineSource;
use crate::shell_stage_command::ShellStageCommand;
use cloud_terrastodon_auth_cli::AgentAccountSignIn;
use eyre::Result;

/// The work left after shell preparation and review.
pub(crate) enum ShellExecutionPlan {
    AgentAccountSignIn(AgentAccountSignIn),
    Pipeline {
        /// Corresponds to the last `commands.len()` entries in the approval stages.
        commands: Vec<ShellStageCommand>,
        tool_results: Option<ShellToolResults>,
        admit: Option<fn(&AgentShellStage) -> Result<()>>,
        source: ShellPipelineSource,
    },
}
