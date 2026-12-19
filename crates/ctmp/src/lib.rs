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
pub const CTMP_VOX_TRANSPORT: &str = "ctmp-vox-v3";
pub const PLAYBACK_INTERRUPTION_TYPE_ID: &str = "ctmp::PlaybackInterruption";
pub const PLAYBACK_STATE_TYPE_ID: &str = "ctmp::PlaybackState";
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

pub const PROTOCOL: u32 = 3;
mod ctmp_call_request;
pub use ctmp_call_request::CtmpCallRequest;
mod ctmp_item_error;
pub use ctmp_item_error::CtmpItemError;
mod ctmp_control_message;
pub use ctmp_control_message::CtmpControlMessage;
mod ctmp_stream_event;
pub use ctmp_stream_event::CtmpStreamEvent;
mod type_graph_validator;
pub use type_graph_validator::validate_ctmp_payload;
