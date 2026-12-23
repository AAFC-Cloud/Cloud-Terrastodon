use super::CliOutput;
use super::CliOutputValue;
use super::OutputFormat;
use super::successful_output::SuccessfulOutput;
use super::write_facet::write_facet;
use facet::Facet;
use facet_reflect::Peek;
use std::io::Write;
use std::sync::Arc;
use teamy_cancellation::CancellationScope;

pub(super) struct FacetWithTextCliOutput<T, F> {
    pub value: Arc<T>,
    pub write_text: F,
}

impl<T, F: 'static> CliOutputValue for FacetWithTextCliOutput<T, F>
where
    T: Facet<'static> + Send + Sync + 'static,
    F: Fn(&T, &mut dyn Write, &CancellationScope) -> eyre::Result<()> + Send + Sync,
{
    fn success(&self) -> Option<CliOutput> {
        Some(CliOutput::new(SuccessfulOutput(Ok(self.value.clone()))))
    }

    fn peek_facet(&self) -> Option<Peek<'_, 'static>> {
        Some(Peek::new(self.value.as_ref()))
    }

    fn write_to(
        &self,
        format: OutputFormat,
        writer: &mut dyn Write,
        cancellation: &CancellationScope,
    ) -> eyre::Result<()> {
        if matches!(format, OutputFormat::Text | OutputFormat::Ansi) {
            (self.write_text)(&self.value, writer, cancellation)
        } else {
            write_facet(self.value.as_ref(), format, writer, cancellation)
        }
    }
}
