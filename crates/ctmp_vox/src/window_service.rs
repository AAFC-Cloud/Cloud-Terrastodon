use crate::WindowAction;
use crate::WindowControl;
use crate::WindowReply;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc;
use tokio::sync::oneshot;

pub type WindowRequest = (WindowAction, oneshot::Sender<WindowReply>);

#[derive(Clone)]
pub struct WindowService {
    pub secret: String,
    pub queue: mpsc::Sender<WindowRequest>,
    pub repaint: Arc<dyn Fn() + Send + Sync>,
}

impl WindowControl for WindowService {
    async fn request(&self, token: String, action: WindowAction) -> WindowReply {
        if token != self.secret {
            return WindowReply::Error("Window authentication failed".into());
        }
        let (reply, response) = oneshot::channel();
        match self.queue.try_send((action, reply)) {
            Ok(()) => {}
            Err(mpsc::error::TrySendError::Full(_)) => {
                return WindowReply::Error("Window busy".into());
            }
            Err(mpsc::error::TrySendError::Closed(_)) => {
                return WindowReply::Error("Window closed".into());
            }
        }
        (self.repaint)();
        match tokio::time::timeout(Duration::from_secs(12), response).await {
            Ok(Ok(answer)) => answer,
            Ok(Err(_)) => WindowReply::Error("Window closed".into()),
            Err(_) => WindowReply::Error("Window did not respond in time".into()),
        }
    }
}
