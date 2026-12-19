use cloud_terrastodon_ctmp::CtmpCallRequest;
use cloud_terrastodon_ctmp::CtmpControlMessage as Control;
use cloud_terrastodon_ctmp::CtmpStreamEvent as Event;
use cloud_terrastodon_ctmp::ModDescriptor;
use eyre::Result;
use tokio::sync::mpsc::Receiver;
use tokio::sync::mpsc::Sender;
use tokio::sync::mpsc::channel;
use tokio::sync::mpsc::error::TrySendError;
use vox::Rx;
use vox::Tx;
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
    let mut work = Box::pin(run(request, tx, commands));
    let mut pending = None;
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
            permit = control.reserve(), if pending.is_some() && done.is_none() => {
                match permit {
                    Ok(permit) => {
                        if let Some(message) = pending.take() {
                            permit.send(message);
                        }
                    }
                    Err(_) if cancelled => break Event::Cancelled { summary_json: None },
                    Err(error) => break Event::Failed(format!("Producer control closed: {error}")),
                }
            }
            packet = controls.recv(), if pending.is_none() || cancelled || done.is_some() => {
                let frame = match packet {
                    Ok(Some(frame)) => frame,
                    Ok(None) => return false,
                    Err(error) => {
                        tracing::warn!(?error, "Vox control receive failed");
                        break Event::Failed(format!("Vox control receive failed: {error:?}"));
                    }
                };
                if cancelled {
                    continue;
                }
                let mut message = None;
                frame.map(|value| message = Some(value));
                let Some(message) = message else {
                    break Event::Failed("Empty control frame".into());
                };
                if let Err(e) = message.validate_for(descriptor, command) {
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
                if done.is_none() {
                    match control.try_send(message) {
                        Ok(()) => {}
                        Err(TrySendError::Full(message)) => pending = Some(message),
                        Err(TrySendError::Closed(_)) if cancelled => {
                            break Event::Cancelled { summary_json: None };
                        }
                        Err(TrySendError::Closed(_)) => {
                            break Event::Failed("Producer control closed".into());
                        }
                    }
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
    drop(work);
    events.send(terminal).await.is_ok()
}
