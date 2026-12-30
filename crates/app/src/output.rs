//! Command output with terminal-friendly text and pipeline-friendly JSON.

mod cli_output;
mod cli_output_value;
mod command_error;
mod command_error_span;
mod facet_cli_output;
mod facet_output_view;
mod facet_with_text_cli_output;
mod output_format;
mod output_presentation;
mod output_writer;
mod successful_output;
mod write_facet;

pub use cli_output::CliOutput;
pub use cli_output_value::CliOutputValue;
pub use command_error::CommandError;
pub use command_error_span::CommandErrorSpan;
pub use output_format::OutputFormat;
pub use output_presentation::OutputPresentation;
pub use write_facet::stdout_supports_ansi_colors;
pub use write_facet::styled_preview_active;
pub use write_facet::with_styled_ansi_colors;
pub use write_facet::write_facet;
pub use write_facet::write_facet_peek;

#[cfg(test)]
mod tests;
