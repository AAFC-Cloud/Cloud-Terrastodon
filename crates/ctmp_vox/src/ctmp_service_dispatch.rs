use cloud_terrastodon_ctmp::{
    CtmpCallRequest, CtmpControlMessage as Control, CtmpStreamEvent as Event, ModDescriptor,
};
use eyre::Result;
use tokio::sync::mpsc::{Receiver, Sender, channel};
use vox::{Rx, Tx};
/// Run a bounded producer. Dropping its future cancels work on disconnect.
/// Pause gates delivery and forwards the signal to the producer.
pub async fn dispatch<F: Future<Output = Result<Option<String>>> + Send>(
    descriptor: &ModDescriptor,
    request: CtmpCallRequest,
    events: Tx<Event>,
    mut controls: Rx<Control>,
    run: impl FnOnce(CtmpCallRequest, Sender<Event>, Receiver<Control>) -> F + Send,
) -> bool {
    let command = match request.validate(descriptor) {
        Ok(c) => c,
        Err(e) => return events.send(Event::Failed(e.to_string())).await.is_ok(),
    };
    let (tx, mut rx) = channel(16);
    let (control, commands) = channel(16);
    let work = run(request, tx, commands);
    tokio::pin!(work);
    let mut paused = false;
    let mut cancelled = false;
    let mut done = None;
    let mut open = true;
    let terminal = loop {
        if !open && let Some(result) = done.take() {
            break match result {
                Ok(summary_json) if cancelled => Event::Cancelled { summary_json },
                Ok(summary_json) => Event::Completed { summary_json },
                Err(e) => Event::Failed(format!("{e:#}")),
            };
        }
        tokio::select! {
            result = &mut work, if done.is_none() => done = Some(result),
            packet = controls.recv(), if !cancelled => {
                let mut message = None;
                if let Ok(Some(frame)) = packet {
                    frame.map(|v| message = Some(v));
                } else {
                    // The caller dropped its channel. Stop work even if a producer
                    // is paused or waiting indefinitely for its next item.
                    return false;
                }
                let Some(message) = message else { return false };
                if let Err(e) = message.validate_for(descriptor,command) {
                    break Event::Failed(e.to_string());
                }
                match &message {
                    Control::Pause => paused = true,
                    Control::Resume => paused = false,
                    Control::Cancel { .. } => {
                        paused = false;
                        cancelled = true;
                    }
                    Control::Command { .. } => {}
                }
                if done.is_none() && control.try_send(message).is_err() {
                    break Event::Failed("producer control unavailable".into());
                }
            }
            item = rx.recv(), if open && !paused => match item {
                None => open = false,
                Some(Event::Completed { .. } | Event::Failed(_) | Event::Cancelled { .. }) => {
                    break Event::Failed("producer sent premature terminal".into());
                }
                Some(item) => if events.send(item).await.is_err() { return false; },
            }
        }
    };
    events.send(terminal).await.is_ok()
}
