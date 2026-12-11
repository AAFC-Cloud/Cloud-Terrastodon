//! CT's application tracing setup. Shared capture, reports, and rendering live
//! in `teamy-tracing`; this crate owns subscriber and destination policy.

mod egui_clipboard_filter;
mod figue_default_extraction_terminal_filter;
mod init_tracing;
mod scoped_stop_after_field_visitor;
mod scoped_stop_after_filter;
mod scoped_stop_after_guard;
mod scoped_stop_after_layer;
mod scoped_stop_after_span_id;
mod scoped_stop_after_spec;
mod scoped_stop_after_watcher;
mod simple_css_terminal_filter;
mod simple_css_warning;

pub use init_tracing::init_tracing;
pub use init_tracing::init_tracing_with_terminal;
pub use scoped_stop_after_filter::ScopedStopAfterFilter;
pub use scoped_stop_after_guard::ScopedStopAfterGuard;
pub use scoped_stop_after_layer::ScopedStopAfterLayer;
