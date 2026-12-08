use crate::PipelineInput;
use crate::PipelineInspectionKind;
use crate::PipelinePlanner;
use crate::PipelineStagePlan;
use crate::shell_pipeline_shape::ShellPipelineShape;
use crate::shell_shape_type::ShellShapeType;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_registry::RegisteredShape;
use eyre::Result;
use eyre::bail;
use facet::Facet;

#[derive(Facet)]
pub struct ShapeShowCommand {
    /// A registered type name. Omit it to inspect the preceding pipeline.
    #[facet(figue::positional)]
    pub target: Option<RegisteredShape>,
    /// Maximum number of levels of fields and component types to describe.
    #[facet(figue::named, default = 2)]
    pub depth: usize,
}

impl PipelinePlanner for ShapeShowCommand {
    fn plan(&self, input: PipelineInput) -> Result<PipelineStagePlan> {
        let (shape, kind) = match (self.target, input) {
            (Some(target), PipelineInput::Absent) => (
                ShellPipelineShape::reflected(target.shape()),
                PipelineInspectionKind::RegisteredType,
            ),
            (None, PipelineInput::KnownShape(input)) => {
                (input, PipelineInspectionKind::PipelineOutput)
            }
            (None, PipelineInput::UnknownShape) => {
                bail!("shape could not determine the input type from the pipeline metadata");
            }
            (None, PipelineInput::Absent) => {
                bail!("shape show requires a registered type name or pipeline input");
            }
            (Some(_), _) => {
                bail!("shape show accepts either a registered type name or pipeline input");
            }
        };
        let depth = self.depth;
        Ok(PipelineStagePlan::Inspect {
            output_shape: ShellPipelineShape::reflected(Vec::<ShellShapeType>::SHAPE),
            evaluate: Box::new(move |scope| Ok(CliOutput::facet(shape.describe(depth, scope)?))),
            kind,
        })
    }
}

cloud_terrastodon_registry::register_thing!(ShapeShowCommand);
cloud_terrastodon_registry::register_agent_command!(
    ShapeShowCommand,
    ask_by_default: false,
    effects = [],
    requests = [],
    output_shape = Vec::<ShellShapeType>::SHAPE,
);
crate::register_pipeline_planner!(ShapeShowCommand);
