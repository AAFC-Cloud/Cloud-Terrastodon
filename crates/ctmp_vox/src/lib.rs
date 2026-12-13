mod status;
use cloud_terrastodon_ctmp::{Contract, ModDescriptor, Output, TypeGraph};
use eyre::{Result, ensure};
use facet::Facet;
pub use status::Status;

/// Only the v1 status result has a registered runtime codec. Unrelated
/// commands can be planned without being accidentally dispatched as status.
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
