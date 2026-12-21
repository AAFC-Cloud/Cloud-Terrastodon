use super::CliOutput;
use super::OutputFormat;
use facet_reflect::Peek;
use std::io::Write;
use teamy_cancellation::CancellationScope;

/// Custom output for every format, written incrementally to the supplied writer.
/// The value can be shared between worker threads and retained for rendering.
///
/// Prefer [`super::CliOutput::facet_with_text`] for a text-only override with shared
/// JSON and Facet pretty output. JSON must contain data without terminal colors
/// or hyperlinks. Text renderers should use stream-aware color support and
/// detect stdout locally if they emit hyperlinks.
///
/// [`super::CliOutput`] resolves automatic format selection first. The writer checks
/// cancellation between bounded writes; producers should also check the scope
/// during computation that does not write. Already-written bytes remain written
/// when cancelled. Do not buffer an unbounded producer before writing it.
pub trait CliOutputValue: Send + Sync + std::any::Any {
    /// Expose a typed success for a consumer inspecting a completed command.
    /// Dynamically projected renderers may only have a borrowed Peek.
    fn success(&self) -> Option<CliOutput> {
        None
    }

    /// Borrow the underlying Facet value when this renderer exposes one.
    fn peek_facet(&self) -> Option<Peek<'_, 'static>> {
        None
    }

    /// Borrow the value that collection operators should treat as pipeline rows.
    /// Outputs without an explicit projection use their complete Facet value.
    fn peek_facet_rows(&self) -> Option<Peek<'_, 'static>> {
        self.peek_facet()
    }

    /// Write the selected representation without adding a final newline or flush.
    ///
    /// # Errors
    /// Returns rendering, writing, or cancellation errors.
    fn write_to(
        &self,
        format: OutputFormat,
        writer: &mut dyn Write,
        cancellation: &CancellationScope,
    ) -> eyre::Result<()>;
}
