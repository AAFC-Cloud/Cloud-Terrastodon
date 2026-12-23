use super::OutputFormat;
use color_eyre::owo_colors::OwoColorize;
use color_eyre::owo_colors::Stream;
use eyre::Context;
use facet::Facet;
use facet_json::peek_to_writer_std_pretty;
use facet_pretty::ColorMode;
use facet_pretty::PrettyPrinter;
use facet_reflect::Peek;
use std::fmt;
use std::io::Write;
use teamy_cancellation::CancellationScope;

tokio::task_local! {
    // A GUI preview supports styled text independently of the process stdout.
    // Scope this to the synchronous render, never the process color settings.
    pub(super) static STYLED_PREVIEW: ();
}

/// Render a Facet value using the shared CLI format and color policy.
///
/// Custom [`super::CliOutputValue`] implementations can retain an owned value and
/// pass a borrowed projection here without cloning its records. The caller's
/// output boundary resolves the format and supplies the cancellation-aware writer
/// and final newline.
pub fn write_facet<'facet, T: Facet<'facet>>(
    value: &T,
    format: OutputFormat,
    writer: &mut dyn Write,
    _cancellation: &CancellationScope,
) -> eyre::Result<()> {
    write_facet_output(Peek::new(value), format, writer, |printer, formatter| {
        printer.format_to(value, formatter)
    })
}

/// Render a type-erased view with the same format and color policy as `write_facet`.
pub fn write_facet_peek(
    value: Peek<'_, '_>,
    format: OutputFormat,
    writer: &mut dyn Write,
) -> eyre::Result<()> {
    write_facet_output(value, format, writer, |printer, formatter| {
        formatter.write_str(&printer.format_peek(value))
    })
}

fn write_facet_output(
    value: Peek<'_, '_>,
    format: OutputFormat,
    writer: &mut dyn Write,
    pretty: impl Fn(&PrettyPrinter, &mut fmt::Formatter<'_>) -> fmt::Result,
) -> eyre::Result<()> {
    match format {
        OutputFormat::Ansi => {
            let colored = fmt::from_fn(|formatter| {
                pretty(
                    &PrettyPrinter::new().with_colors(ColorMode::Always),
                    formatter,
                )
            });
            write!(writer, "{colored}").wrap_err("failed to write Facet command output")
        }
        OutputFormat::Text | OutputFormat::FacetPretty => {
            let plain = fmt::from_fn(|formatter| {
                pretty(
                    &PrettyPrinter::new().with_colors(ColorMode::Never),
                    formatter,
                )
            });
            let colored = fmt::from_fn(|formatter| {
                pretty(
                    &PrettyPrinter::new().with_colors(ColorMode::Always),
                    formatter,
                )
            });
            if STYLED_PREVIEW.try_with(|_| ()).is_ok() {
                write!(writer, "{colored}")
            } else {
                write!(
                    writer,
                    "{}",
                    plain.if_supports_color(Stream::Stdout, |_| &colored)
                )
            }
            .wrap_err("failed to write Facet command output")
        }
        OutputFormat::Json => peek_to_writer_std_pretty(writer, value)
            .wrap_err("failed to serialize or write command output as JSON"),
        OutputFormat::Auto => {
            unreachable!("CliOutput resolves automatic selection before invoking renderers")
        }
    }
}
