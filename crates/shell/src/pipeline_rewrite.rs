use crate::AgentShellStage;
use crate::PipelineInspection;
use crate::PipelineInspectionKind;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use eyre::bail;
use teamy_cancellation::CancellationScope;

/// Metadata-only prefixes never become executable. A test still runs the
/// authorized test command itself, because it reads a saved profile.
pub(crate) enum PipelineRewrite {
    Inspect {
        position: usize,
        evaluate: PipelineInspection,
        kind: PipelineInspectionKind,
    },
    Test {
        position: usize,
        stages: Vec<AgentShellStage>,
    },
}
impl PipelineRewrite {
    pub fn position(&self) -> usize {
        match self {
            Self::Inspect { position, .. } | Self::Test { position, .. } => *position,
        }
    }
    pub fn first_command(&self) -> usize {
        match self {
            Self::Inspect { position, .. } => *position,
            Self::Test { position, .. } => position - 1,
        }
    }
    pub fn evaluate(self, scope: &CancellationScope) -> Result<CliOutput> {
        match self {
            Self::Inspect { evaluate, .. } => evaluate(scope),
            Self::Test { .. } => {
                bail!("Profile tests cannot run inside a rule");
            }
        }
    }
}
