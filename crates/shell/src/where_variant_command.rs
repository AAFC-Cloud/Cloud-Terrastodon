use crate::AgentShellCommand;
use crate::PipelineInput;
use crate::PipelinePlanner;
use crate::PipelineStagePlan;
use crate::result_projection::ResultProjection;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use teamy_cancellation::CancellationScope;

/// Find a named enum variant in a collection and return its payloads.
#[derive(Clone, Facet)]
pub struct WhereVariantCommand {
    /// Variant name, matched case-insensitively.
    #[facet(figue::positional)]
    pub variant: String,
}

impl WhereVariantCommand {
    pub(crate) fn prepare(&self) -> Result<(&'static AgentShellCommand, String, bool)> {
        ensure!(
            !self.variant.is_empty(),
            "where-variant requires a variant name"
        );
        let command = AgentShellCommand::for_args(self)?;
        Ok((
            command,
            format!("{} {:?}", command.name, self.variant),
            false,
        ))
    }

    pub(crate) fn invoke(
        self,
        input: Option<CliOutput>,
        scope: &CancellationScope,
    ) -> Result<CliOutput> {
        ResultProjection::Match(&self.variant).invoke(input, scope)
    }
}

impl PipelinePlanner for WhereVariantCommand {
    fn plan(&self, input: PipelineInput) -> Result<PipelineStagePlan> {
        ResultProjection::Match(&self.variant).plan(input)
    }
}

cloud_terrastodon_registry::register_thing!(WhereVariantCommand);
crate::register_pipeline_planner!(WhereVariantCommand);

cloud_terrastodon_registry::register_agent_command!(
    WhereVariantCommand,
    ask_by_default: false,
    effects = [],
);
