use crate::AgentShellCommand;
use crate::shell_pipeline_shape::ShellPipelineShape;
use crate::shell_shape_type::ShellShapeType;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use eyre::bail;
use facet::Facet;
use teamy_cancellation::CancellationScope;

#[derive(Facet)]
pub struct StandaloneShellShapeArgs {
    /// Maximum number of levels of fields and component types to describe.
    #[facet(figue::named, default = 2)]
    pub depth: usize,
}

impl StandaloneShellShapeArgs {
    pub(crate) fn static_output_shape(&self) -> ShellPipelineShape {
        ShellPipelineShape::reflected(<Vec<ShellShapeType>>::SHAPE)
    }

    pub(crate) fn prepare(&self) -> Result<(&'static AgentShellCommand, String, bool)> {
        let command = AgentShellCommand::for_args(self)?;
        Ok((
            command,
            format!("{} --depth {}", command.name, self.depth),
            false,
        ))
    }

    pub(crate) fn invoke(
        self,
        input: Option<CliOutput>,
        scope: &CancellationScope,
    ) -> Result<CliOutput> {
        let Some(input) = input else {
            bail!("shape requires input from a previous command");
        };
        input.project_facet(|value| ShellShapeType::describe(value.shape(), self.depth, scope))
    }
}

cloud_terrastodon_registry::register_agent_command!(StandaloneShellShapeArgs, ask_by_default: false, effects = []);
