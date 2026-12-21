use super::CliOutput;
use super::CommandErrorSpan;
use super::OutputFormat;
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
            message: error.to_string(),
            causes: error.chain().skip(1).map(ToString::to_string).collect(),
            spans,
            report,
        }
    }

    /// Reading a previous failure succeeds, yielding an Err for shell projections.
    pub fn into_output(self) -> CliOutput {
        CliOutput::facet_with_text(Err::<(), Self>(self), |result, writer, _| {
            if let Err(error) = result {
                writer.write_all(error.report.as_bytes())?;
            }
            Ok(())
        })
        .with_default_format(OutputFormat::Text)
    }
}
