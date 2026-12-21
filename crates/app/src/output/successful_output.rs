use super::CliOutputValue;
use super::CommandError;
use super::OutputFormat;
use super::write_facet;
use facet::Facet;
use facet_reflect::Peek;
use std::io::Write;
use std::sync::Arc;
use teamy_cancellation::CancellationScope;

/// A result view shares its payload with the original renderer. Keeping this
/// renderer separate prevents recursive instantiation of Result<Result<…>>.
pub(super) struct SuccessfulOutput<T>(pub Result<Arc<T>, CommandError>);

impl<T: Facet<'static> + Send + Sync + 'static> CliOutputValue for SuccessfulOutput<T> {
    fn peek_facet(&self) -> Option<Peek<'_, 'static>> {
        Some(Peek::new(&self.0))
    }

    fn write_to(
        &self,
        format: OutputFormat,
        writer: &mut dyn Write,
        cancellation: &CancellationScope,
    ) -> eyre::Result<()> {
        write_facet(&self.0, format, writer, cancellation)
    }
}
