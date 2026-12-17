use cloud_terrastodon_ctmp::{CtmpCallRequest, CtmpControlMessage, CtmpStreamEvent};
use vox::{Rx, Tx};
#[vox::service]
pub trait CtmpService {
    async fn describe(&self) -> String;
    async fn invoke(
        &self,
        request: CtmpCallRequest,
        events: Tx<CtmpStreamEvent>,
        control: Rx<CtmpControlMessage>,
    ) -> bool;
}
