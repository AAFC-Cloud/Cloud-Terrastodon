use crate::WindowAction;
use crate::WindowReply;

#[vox::service]
pub trait WindowControl {
    async fn request(&self, token: String, action: WindowAction) -> WindowReply;
}
