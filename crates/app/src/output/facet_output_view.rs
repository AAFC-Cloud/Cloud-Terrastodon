use super::CliOutputValue;
use super::OutputFormat;
use super::write_facet::write_facet_peek;
use eyre::OptionExt;
use facet_reflect::Peek;
use std::io::Write;
use std::sync::Arc;
use teamy_cancellation::CancellationScope;

/// Keep the source alive so each inspection can borrow its original Facet field.
pub(super) struct FacetOutputView<F> {
    pub source: Arc<dyn CliOutputValue>,
    pub project: F,
    pub pipeline_rows: bool,
}

impl<F: 'static> CliOutputValue for FacetOutputView<F>
where
    F: for<'a> Fn(Peek<'a, 'static>) -> Option<Peek<'a, 'static>> + Send + Sync,
{
    fn peek_facet(&self) -> Option<Peek<'_, 'static>> {
        let source = if self.pipeline_rows {
            self.source.peek_facet_rows()
        } else {
            self.source.peek_facet()
        };
        (self.project)(source?)
    }

    fn write_to(
        &self,
        format: OutputFormat,
        writer: &mut dyn Write,
        cancellation: &CancellationScope,
    ) -> eyre::Result<()> {
        cancellation.bail_if_cancelled()?;
        let view = self
            .peek_facet()
            .ok_or_eyre("command output projection is unavailable")?;
        write_facet_peek(view, format, writer)
    }
}
