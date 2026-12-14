mod audio;
mod audio_event;
mod audio_service;
#[cfg(test)]
mod audio_tests;
pub use audio::{Audio, AudioClient, dispatch};
pub use audio_event::AudioEvent;
pub use vox::channel;
mod status;
use cloud_terrastodon_ctmp::{Contract, ModDescriptor, Output, TypeGraph};
use eyre::{Result, ensure};
use facet::Facet;
pub use status::Status;

/// Ensure the advertised status graph matches the registered codec.
pub fn check_status(descriptor: &ModDescriptor, contract: &Contract) -> Result<()> {
    let mut graph = TypeGraph::new(&descriptor.id);
    let output = graph.export(Status::SHAPE)?;
    ensure!(
        contract.output == Output::Value(output)
            && graph
                .finish()
                .iter()
                .all(|(name, thing)| descriptor.things.get(name) == Some(thing)),
        "no matching Vox status codec for {}",
        contract.input
    );
    Ok(())
}
pub use vox::{acceptor_on, initiator_on};
pub use vox_stream::StreamLink;

#[vox::service]
pub trait Provider {
    /// Returns the linked registration before receiving any call arguments.
    async fn describe(&self) -> String;
    async fn status(&self, command: String, arguments: String) -> Status;
}
mod window_action;
mod window_event;
mod window_event_kind;
mod window_reply;
mod window_service;
pub use vox::transport::local::LocalLink;
pub use vox::transport::local::LocalLinkAcceptor;
pub use vox::transport::local::path_to_pipe_name;
pub use window_action::WindowAction;
pub use window_event::WindowEvent;
pub use window_event_kind::WindowEventKind;
pub use window_reply::WindowReply;
pub use window_service::WindowRequest;
pub use window_service::WindowService;

#[vox::service]
pub trait WindowControl {
    async fn request(&self, token: String, action: WindowAction) -> WindowReply;
}
