use crate::NotebookCellId;
use crate::NotebookCellResult;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_app::OutputFormat;
use cloud_terrastodon_app::output::CommandError;
use cloud_terrastodon_execution::ValueProvenance;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use facet_value::Value;
use facet_value::peek_to_value;
use teamy_cancellation::CancellationScope;

/// The data a window can return to a separate shell process. Never transfers
/// the renderer, live handle or authority to execute the original command.
#[derive(Debug, Clone, Eq, PartialEq, Facet)]
pub struct NotebookCellOutputSnapshot {
    pub cell: NotebookCellId,
    pub result: Result<Value, CommandError>,
    /// Presentation metadata kept outside the value exposed to shell queries.
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub styled_report: Option<String>,
    pub provenance: ValueProvenance,
    pub max_share_tokens: Option<u64>,
}

impl NotebookCellOutputSnapshot {
    /// The host checks the live and saved disclosure settings before capture.
    pub fn capture(
        cell: NotebookCellId,
        outcome: &NotebookCellResult,
        scope: &CancellationScope,
    ) -> Result<Self> {
        ensure!(
            !outcome.provenance().has_hidden_content(),
            "Cell output is hidden"
        );
        let (result, styled_report, max_share_tokens) = match outcome {
            NotebookCellResult::Failure {
                error,
                styled_report,
                ..
            } => (Err(error.clone()), styled_report.clone(), None),
            NotebookCellResult::Success(output) => {
                let value = match output.peek_facet() {
                    Some(peek) => peek_to_value(peek)?,
                    None => output
                        .render(Some(OutputFormat::Text), false, scope)?
                        .map_or(Value::NULL, Value::from),
                };
                (Ok(value), None, output.max_share_tokens())
            }
        };
        Ok(Self {
            cell,
            result,
            styled_report,
            provenance: outcome.provenance().clone(),
            max_share_tokens,
        })
    }

    pub fn into_output(self) -> CliOutput {
        let mut output = match self.result {
            Ok(value) => CliOutput::facet(Ok::<_, CommandError>(value)),
            Err(error) => error.into_output_with_styling(self.styled_report),
        }
        .with_provenance(self.provenance);
        if let Some(limit) = self.max_share_tokens {
            output = output.with_max_share_tokens(limit);
        }
        output
    }
}
