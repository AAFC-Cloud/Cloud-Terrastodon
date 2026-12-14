//! Portable, data-only descriptions of linked operations. Providers retain
//! their services and executable code. Hosts decide admission and policy.
mod argument;
mod command;
mod contract;
mod manifest;
mod mod_descriptor;
mod navigation;
mod output;
mod package;
mod shell_context_kind;
mod stdio_call;
pub use stdio_call::StdioCall;
mod thing;
mod type_graph;

pub use argument::Argument;
pub use command::Command;
pub use contract::Contract;
pub use manifest::Manifest;
pub use mod_descriptor::ModDescriptor;
pub use navigation::Navigation;
pub use output::Output;
pub use package::digest;
pub use package::file_digest;
pub use shell_context_kind::ShellContextKind;
pub use thing::Thing;
pub use type_graph::TypeGraph;

pub const PROTOCOL: u32 = 2;
