use cloud_terrastodon_ctmp::CtmpCallRequest;
use cloud_terrastodon_ctmp::CtmpControlMessage;
use cloud_terrastodon_ctmp::CtmpStreamEvent;
use vox::Rx;
use vox::Tx;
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
