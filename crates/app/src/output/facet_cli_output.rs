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

pub(super) struct FacetCliOutput<T, R> {
    pub value: Arc<T>,
    pub pipeline_rows: fn(&T) -> &R,
}

impl<T, R> CliOutputValue for FacetCliOutput<T, R>
where
    T: Facet<'static> + Send + Sync + 'static,
    R: Facet<'static>,
{
    fn success(&self) -> Option<CliOutput> {
        Some(CliOutput::new(SuccessfulOutput(Ok(self.value.clone()))))
    }

    fn peek_facet(&self) -> Option<Peek<'_, 'static>> {
        Some(Peek::new(self.value.as_ref()))
    }

    fn peek_facet_rows(&self) -> Option<Peek<'_, 'static>> {
        Some(Peek::new((self.pipeline_rows)(&self.value)))
    }

    fn write_to(
        &self,
        format: OutputFormat,
        writer: &mut dyn Write,
        cancellation: &CancellationScope,
    ) -> eyre::Result<()> {
        write_facet(self.value.as_ref(), format, writer, cancellation)
    }
}
