use crate::{Audio, AudioEvent};
use cloud_terrastodon_ctmp::{Argument, StdioCall};
use teamy_cancellation::CancellationToken;
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};
use vox::{Rx, Tx};

#[derive(Clone)]
pub(crate) struct AudioService {
    pub registration: String,
    pub command: String,
    pub spec: Vec<Argument>,
    pub run: fn(&[String], CancellationToken, UnboundedSender<AudioEvent>) -> eyre::Result<()>,
}

impl Audio for AudioService {
    async fn describe(&self) -> String {
        self.registration.clone()
    }
    async fn invoke(&self, request: String, events: Tx<AudioEvent>, mut cancel: Rx<bool>) -> bool {
        let (tx, mut rx) = unbounded_channel();
        let token = CancellationToken::new();
        let worker = token.clone();
        let service = self.clone();
        let task = tokio::task::spawn_blocking(move || -> eyre::Result<()> {
            let call: StdioCall = facet_json::from_str(&request)?;
            let args = call.argv(&service.command, service.spec)?;
            (service.run)(&args, worker, tx)
        });
        let mut stopping = false;
        loop {
            tokio::select! {
                _=cancel.recv(),if !stopping=>{
                    stopping=true;
                    token.request_cancel("CTMP host cancelled invocation");
                }
                event=rx.recv()=>match event{
                    Some(event)=>if events.send(event).await.is_err(){
                        token.request_cancel("CTMP consumer disconnected");
                        return false;
                    },
                    None=>break,
                }
            }
        }
        let end = match task.await {
            Err(error) => AudioEvent::Failed(error.to_string()),
            Ok(_) if token.is_cancelled() => AudioEvent::Cancelled,
            Ok(Err(error)) => AudioEvent::Failed(format!("{error:#}")),
            Ok(Ok(())) => AudioEvent::Completed,
        };
        events.send(end).await.is_ok()
    }
}
