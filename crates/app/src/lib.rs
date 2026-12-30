//! Shared application startup without a prescribed command tree.
//!
//! Define a public root CLI, flatten [`GlobalArgs`], implement [`ApplicationCli`],
//! then pass your handler to [`App::run`]. App supplies Figue's builtin flags
//! through an internal parsing schema. Neither `Debug`, `Arbitrary`, nor registry
//! registration is required on your CLI.
//!
//! `run` owns the process-global error, tracing and signal hooks and a Tokio
//! runtime: call it once, from synchronous `main`. Libraries and tests that only
//! need argument parsing should use [`App::parse_from`] instead. That method does
//! not install startup hooks or resolve authentication; Figue's explicitly
//! requested help/schema export facilities retain their usual behavior.
//! Creating an `eyre::Report` before startup may itself install the default error
//! hook; finish shared startup before creating application error reports.

mod app;
mod app_cli;
mod app_context;
mod application_cli;
mod cancel_on_drop;
mod cli_command;
mod cli_command_arguments;
mod cli_family;
mod cli_pipeline_input;
mod figue_provenance_bridge;
pub use figue_provenance_bridge::figue_field_provenance;
pub use figue_provenance_bridge::figue_provenance_source;
mod global_args;
mod html_text;
pub mod output;
mod parsed_cli;
mod parsed_cli_family;
mod registered_cli_family;
mod registered_cli_leaf;
mod registered_cli_prepare;
mod registered_cli_text_formatter;
mod shape_registry;
mod startup;
#[cfg(feature = "terminal")]
mod terminal_session;
#[cfg(feature = "terminal")]
mod tracing_picker_log_buffer;
#[cfg(windows)]
mod windows_support;

pub use app::App;
pub use app_context::AppContext;
pub use application_cli::ApplicationCli;
pub use cli_command::CliCommand;
pub use cli_command_arguments::CliCommandArguments;
pub use cli_family::CliFamily;
pub use cli_family::CliFamilyFuture;
pub use cli_pipeline_input::CliPipelineInput;
#[doc(hidden)]
pub use cloud_terrastodon_registry as __registry;
pub use cloud_terrastodon_tracing::ScopedStopAfterGuard;
pub use cloud_terrastodon_tracing::ScopedStopAfterLayer;
pub use eyre::Result;
pub use facet;
pub use figue;
pub use global_args::GlobalArgs;
pub use html_text::html_fragment_to_text;
pub use html_text::html_preview_text;
#[doc(hidden)]
pub use linkme as __linkme;
pub use output::CliOutput;
pub use output::CliOutputValue;
pub use output::OutputFormat;
pub use output::OutputPresentation;
pub use output::write_facet;
pub use parsed_cli::ParsedCli;
pub use parsed_cli_family::ParsedCliFamily;
pub use registered_cli_family::RegisteredCliFamily;
pub use registered_cli_leaf::RegisteredCliLeaf;
pub use registered_cli_prepare::RegisteredCliPrepare;
pub use registered_cli_text_formatter::RegisteredCliTextFormatter;
pub use shape_registry::registered_domain_shapes;
pub use shape_registry::resolve_command_output_shape;
pub use startup::install_error_hook;
pub use startup::prepare_process;
pub use teamy_cancellation::CancellationErrorExt;
pub use teamy_cancellation::CancellationScope;
pub use tracing;

#[cfg(test)]
mod tests;
