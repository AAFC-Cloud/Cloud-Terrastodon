use cloud_terrastodon_app::CliOutputValue;
use cloud_terrastodon_app::OutputFormat;
use cloud_terrastodon_app::output::write_facet_peek;
use cloud_terrastodon_registry::SharedFacetValue;
use facet_reflect::Peek;
use std::io::Write;
use teamy_cancellation::CancellationScope;

/// Retains a decoded or computed value whose type was chosen from the registry at runtime.
pub(crate) struct ShellDecodedValue(pub Box<dyn SharedFacetValue>);

impl CliOutputValue for ShellDecodedValue {
    fn peek_facet(&self) -> Option<Peek<'_, 'static>> {
        Some(self.0.peek())
    }

    fn write_to(
        &self,
        format: OutputFormat,
        writer: &mut dyn Write,
        _scope: &CancellationScope,
    ) -> eyre::Result<()> {
        write_facet_peek(self.0.peek(), format, writer)
    }
}
