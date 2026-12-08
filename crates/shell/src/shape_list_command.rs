use crate::PipelineInput;
use crate::PipelineInspectionKind;
use crate::PipelinePlanner;
use crate::PipelineStagePlan;
use crate::shell_pipeline_shape::ShellPipelineShape;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_registry::RegisteredShape;
use eyre::Result;
use eyre::ensure;
use facet::Facet;

#[derive(Facet)]
pub struct ShapeListCommand {}

impl PipelinePlanner for ShapeListCommand {
    fn plan(&self, input: PipelineInput) -> Result<PipelineStagePlan> {
        ensure!(!input.is_present(), "shape list requires no pipeline input");
        Ok(PipelineStagePlan::Inspect {
            output_shape: ShellPipelineShape::reflected(Vec::<RegisteredShape>::SHAPE),
            evaluate: Box::new(|_| {
                Ok(CliOutput::facet_with_text(
                    RegisteredShape::linked().to_vec(),
                    |shapes, writer, scope| {
                        for shape in shapes {
                            scope.bail_if_cancelled()?;
                            writeln!(writer, "{shape}")?;
                        }
                        Ok(())
                    },
                ))
            }),
            kind: PipelineInspectionKind::ShapeCatalogue,
        })
    }
}

cloud_terrastodon_registry::register_thing!(ShapeListCommand);
cloud_terrastodon_registry::register_agent_command!(
    ShapeListCommand,
    ask_by_default: false,
    effects = [],
    requests = [],
    output_shape = Vec::<RegisteredShape>::SHAPE,
);
crate::register_pipeline_planner!(ShapeListCommand);
