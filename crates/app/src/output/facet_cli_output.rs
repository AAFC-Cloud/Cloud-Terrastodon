use super::CliOutputValue;
use super::OutputFormat;
use super::write_facet::write_facet;
use facet::Facet;
use facet_reflect::Peek;
use std::io::Write;
use teamy_cancellation::CancellationScope;

pub(super) struct FacetCliOutput<T> {
    pub value: T,
}

impl<T> CliOutputValue for FacetCliOutput<T>
where
    T: Facet<'static> + Send + 'static,
{
    fn peek_facet(&self) -> Option<Peek<'_, 'static>> {
        Some(Peek::new(&self.value))
    }

    fn write_to(
        &self,
        format: OutputFormat,
        writer: &mut dyn Write,
        cancellation: &CancellationScope,
    ) -> eyre::Result<()> {
        write_facet(&self.value, format, writer, cancellation)
    }
}
