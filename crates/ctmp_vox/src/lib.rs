mod ctmp_service;
mod ctmp_service_dispatch;
#[cfg(test)]
mod ctmp_v3_tests;
pub use ctmp_service::{CtmpService, CtmpServiceClient as CtmpClient, CtmpServiceDispatcher};
pub use ctmp_service_dispatch::dispatch;
pub use vox::{Rx, Tx, acceptor_on, channel, initiator_on};
pub use vox_stream::StreamLink;
mod status;
pub use status::Status;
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
