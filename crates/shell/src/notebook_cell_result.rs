use crate::NotebookCellKind;
use crate::NotebookCellState;
use crate::ShellVariables;
use crate::shell_stage_failure::ShellStageFailure;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_app::OutputFormat;
use cloud_terrastodon_app::output::CommandError;
use cloud_terrastodon_execution::ValueProvenance;
use eyre::Report;
use eyre::Result;
use facet_value::peek_to_value;
use teamy_cancellation::CancellationScope;

/// A completed cell keeps its renderer in memory until a reader asks for a
/// reflected Result. A failure keeps the disclosure restrictions of its inputs.
pub enum NotebookCellResult {
    Success(CliOutput),
    Failure {
        error: CommandError,
        styled_report: Option<String>,
        provenance: ValueProvenance,
    },
}

impl NotebookCellResult {
    pub fn failure(report: &Report, provenance: ValueProvenance) -> Self {
        let styled = format!("{report:?}");
        let plain = strip_ansi_escapes::strip_str(&styled);
        Self::Failure {
            styled_report: (plain != styled).then_some(styled),
            error: CommandError::capture(report, plain),
            provenance,
        }
    }

    pub fn failure_provenance(
        source: &str,
        report: &Report,
        variables: &ShellVariables,
    ) -> ValueProvenance {
        // Fall back to the cell's direct bindings for errors before dispatch.
        let stage = report
            .downcast_ref::<ShellStageFailure>()
            .map(|failed| failed.provenance.clone())
            .unwrap_or_default();
        let (_, reads) =
            NotebookCellState::extract_variable_dependencies(NotebookCellKind::Code, source);
        reads
            .iter()
            .filter_map(|name| variables.get(name))
            .fold(stage, |combined, input| combined.join(input.provenance()))
    }

    pub fn provenance(&self) -> &ValueProvenance {
        match self {
            Self::Success(output) => output.provenance(),
            Self::Failure { provenance, .. } => provenance,
        }
    }

    pub fn view(&self, scope: &CancellationScope) -> Result<CliOutput> {
        match self {
            Self::Failure {
                error,
                styled_report,
                provenance,
            } => Ok(error
                .clone()
                .into_output_with_styling(styled_report.clone())
                .with_provenance(provenance.clone())),
            Self::Success(value) => {
                if let Some(success) = value.success_view()? {
                    return Ok(success);
                }
                // Borrowed projections have no owned concrete T to wrap. Keep
                // their structured Facet value. Text-only renderers remain text.
                let projection = if let Some(peek) = value.peek_facet() {
                    CliOutput::facet(Ok::<_, CommandError>(peek_to_value(peek)?))
                } else if let Some(text) = value.render(Some(OutputFormat::Text), false, scope)? {
                    CliOutput::facet(Ok::<_, CommandError>(text))
                } else {
                    CliOutput::facet(Ok::<_, CommandError>(()))
                };
                value.clone_value().project_facet_output(projection)
            }
        }
    }
}
