use super::CliOutput;
use super::CommandErrorSpan;
use super::OutputFormat;
use super::write_facet::STYLED_PREVIEW;
use eyre::Report;
use facet::Facet;

/// A failed command retained as inspectable data. Text keeps the original
/// diagnostic, including handler-specific notes, source location and traces.
#[derive(Debug, Clone, Eq, PartialEq, Facet)]
pub struct CommandError {
    pub message: String,
    pub causes: Vec<String>,
    pub spans: Vec<CommandErrorSpan>,
    pub report: String,
}

impl CommandError {
    pub fn capture(error: &Report, report: String) -> Self {
        let mut spans = Vec::new();
        if let Some(trace) = error
            .handler()
            .downcast_ref::<color_eyre::Handler>()
            .and_then(|handler| handler.span_trace())
        {
            trace.with_spans(|meta, fields| {
                spans.push(CommandErrorSpan {
                    name: meta.name().into(),
                    target: meta.target().into(),
                    fields: fields.into(),
                    file: meta.file().map(str::to_owned),
                    line: meta.line(),
                });
                true
            });
        }
        Self {
            message: strip_ansi_escapes::strip_str(error.to_string()),
            causes: error
                .chain()
                .skip(1)
                .map(|cause| strip_ansi_escapes::strip_str(cause.to_string()))
                .collect(),
            spans,
            report,
        }
    }

    /// Reading a previous failure succeeds, yielding an Err for shell projections.
    pub fn into_output(self) -> CliOutput {
        self.into_output_with_styling(None)
    }

    /// Only the GUI preview can opt into the diagnostic's colors. The typed
    /// error, terminal output and text copied from the preview stay plain.
    pub fn into_output_with_styling(self, styled_report: Option<String>) -> CliOutput {
        let styled_report =
            styled_report.filter(|styled| strip_ansi_escapes::strip_str(styled) == self.report);
        CliOutput::facet_with_text(Err::<(), Self>(self), move |result, writer, _| {
            if let Err(error) = result {
                let text = styled_report
                    .as_deref()
                    .filter(|_| STYLED_PREVIEW.try_with(|_| ()).is_ok())
                    .unwrap_or(&error.report);
                writer.write_all(text.as_bytes())?;
            }
            Ok(())
        })
        .with_default_format(OutputFormat::Text)
    }
}
