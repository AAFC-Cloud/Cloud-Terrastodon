use crate::PlaybackInterruption;
use crate::PlaybackProgress;
use crate::PlaybackSession;
use crate::PlaybackState;
use cloud_terrastodon_ctmp::CtmpControlMessage;
use cloud_terrastodon_ctmp::CtmpStreamEvent;
use cloud_terrastodon_execution::CallerPrincipal;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::LiveHandle;
use cloud_terrastodon_execution::LiveHandleId;
use cloud_terrastodon_execution::ResourceCapabilityRight;
use cloud_terrastodon_execution::ResourceDescriptor;
use cloud_terrastodon_execution::ResourceKind;
use cloud_terrastodon_execution::ValueProvenance;
use eyre::Result;
use eyre::WrapErr;
use eyre::eyre;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use std::time::Duration;
use tokio::sync::mpsc::Receiver;
use tokio::sync::mpsc::Sender;
use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::mpsc::{self};
use tokio::sync::watch;
use tokio::time::Instant;
use tokio::time::sleep_until;
use tokio::time::timeout_at;

/// Owning playback lease. The supervisor owns only channels, never a strong lease.
pub struct LivePlaybackHandle {
    id: LiveHandleId,
    owner: CallerPrincipal,
    revoked: AtomicBool,
    cancel: UnboundedSender<Instant>,
    state: watch::Receiver<PlaybackState>,
}
impl LivePlaybackHandle {
    pub const DRAIN: Duration = Duration::from_secs(5);
    /// Consume validated CTMP playback events. Only backend acknowledgments advance playback.
    pub fn register(
        executor: &CloudTerrastodonExecutor,
        input: ValueProvenance,
        controls: Sender<CtmpControlMessage>,
        mut events: Receiver<CtmpStreamEvent>,
    ) -> Arc<Self> {
        let (cancel, mut requests) = mpsc::unbounded_channel();
        let (updates, state) = watch::channel(PlaybackState::Queued);
        let lease = Arc::new(Self {
            id: LiveHandleId::new(),
            owner: executor.caller().clone(),
            revoked: AtomicBool::new(false),
            cancel,
            state,
        });
        executor
            .live_handles()
            .register(&(lease.clone() as Arc<dyn LiveHandle>));
        let owner = lease.owner.clone();
        tokio::spawn(async move {
            let hidden = input.has_hidden_content();
            let mut session = PlaybackSession::new(input);
            let mut deadline = None;
            let result: Result<()> = async {
                loop {
                    let event = tokio::select! {
                        biased;
                        Some(end) = requests.recv(), if deadline.is_none() => {
                            deadline = Some(end);
                            let cancel = CtmpControlMessage::Cancel { reason: None };
                            timeout_at(end, controls.send(cancel))
                                .await
                                .wrap_err("Playback cancellation timed out")?
                                .wrap_err("Sending playback cancellation")?;
                            continue;
                        }
                        _ = async {
                            if let Some(end) = deadline {
                                sleep_until(end).await;
                            }
                        }, if deadline.is_some() => {
                            return Err(eyre!("playback cancellation timed out"));
                        }
                        event = events.recv() => {
                            event.ok_or_else(|| eyre!("playback provider disconnected"))?
                        }
                    };
                    let next = match event {
                        CtmpStreamEvent::StateUpdate { payload_json, .. } => {
                            match facet_json::from_str::<PlaybackState>(&payload_json)? {
                                state @ (PlaybackState::Playing | PlaybackState::Paused) => state,
                                _ => return Err(eyre!("invalid playback update")),
                            }
                        }
                        CtmpStreamEvent::Completed { .. } => PlaybackState::Completed,
                        CtmpStreamEvent::Cancelled { summary_json } => {
                            let report = match summary_json {
                                Some(json) => facet_json::from_str(&json)?,
                                None if session.state() == &PlaybackState::Queued => {
                                    PlaybackInterruption {
                                        progress: PlaybackProgress::Unknown,
                                        elapsed: Duration::ZERO,
                                        spoken_prefix: None,
                                        remaining_text: None,
                                        disclosure: Default::default(),
                                    }
                                }
                                None => return Err(eyre!("missing interruption report")),
                            };
                            PlaybackState::Interrupted(report)
                        }
                        CtmpStreamEvent::Failed(reason) => {
                            return Err(eyre!("Playback provider failed: {reason}"));
                        }
                        _ => continue,
                    };
                    session.transition(next)?;
                    let published = match session.state() {
                        PlaybackState::Interrupted(report) => {
                            PlaybackState::Interrupted(report.redacted_for_caller(&owner))
                        }
                        state => state.clone(),
                    };
                    let terminal = matches!(
                        published,
                        PlaybackState::Completed | PlaybackState::Interrupted(_)
                    );
                    updates.send_replace(published);
                    if terminal {
                        return Ok(());
                    }
                }
            }
            .await;
            if let Err(error) = result {
                let reason = if hidden {
                    "Hidden playback failed".to_owned()
                } else {
                    format!("{error:#}")
                };
                tracing::warn!(%reason, "Playback session failed");
                updates.send_replace(PlaybackState::Failed(reason));
            }
        });
        lease
    }
    pub fn state(&self) -> PlaybackState {
        self.state.borrow().clone()
    }
    fn signal(&self, timeout: Duration) {
        if let Err(error) = self.cancel.send(Instant::now() + timeout.min(Self::DRAIN)) {
            tracing::debug!(%error, "Playback session already closed");
        }
    }
    pub async fn interrupt(&self, timeout: Duration) -> Result<PlaybackInterruption> {
        self.signal(timeout);
        let mut state = self.state.clone();
        tokio::time::timeout(timeout, async {
            loop {
                match state.borrow_and_update().clone() {
                    PlaybackState::Interrupted(report) => return Ok(report),
                    PlaybackState::Failed(reason) => return Err(eyre!("{reason}")),
                    PlaybackState::Completed => return Err(eyre!("playback already completed")),
                    _ => {}
                }
                state.changed().await?;
            }
        })
        .await?
    }
}
impl Drop for LivePlaybackHandle {
    fn drop(&mut self) {
        self.signal(Self::DRAIN);
    }
}
impl LiveHandle for LivePlaybackHandle {
    fn handle_id(&self) -> LiveHandleId {
        self.id
    }
    fn descriptor(&self) -> ResourceDescriptor {
        let revoked = self.revoked.load(Ordering::Acquire);
        ResourceDescriptor {
            kind: ResourceKind::LivePlaybackHandle,
            id: self.id.to_string(),
            owner: self.owner.clone(),
            live_handle_id: Some(self.id),
            generation: u64::from(revoked),
            rights: vec![
                ResourceCapabilityRight::Read,
                ResourceCapabilityRight::Control,
            ],
            required_rights: vec![],
            revoked,
            label: None,
        }
    }
    fn revoke(&self) {
        if !self.revoked.swap(true, Ordering::AcqRel) {
            self.signal(Self::DRAIN)
        }
    }
    fn receipt_summary(&self) -> String {
        "Audio playback".into()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_cache::WorkCache;
    use cloud_terrastodon_execution::AnonymousAuthenticationProvider;
    use cloud_terrastodon_execution::DisclosurePolicy;
    use teamy_cancellation::CancellationToken;
    #[tokio::test]
    async fn supervised_teardown() -> Result<()> {
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                );
                for mode in 0..3 {
                    let (tx, mut commands) = mpsc::channel(1);
                    let (events, rx) = mpsc::channel(2);
                    let lease = LivePlaybackHandle::register(
                        &executor,
                        ValueProvenance::new().mark_hidden(),
                        tx,
                        rx,
                    );
                    let mut status = lease.state.clone();
                    if mode == 0 {
                        let id = lease.id;
                        drop(lease);
                        assert!(executor.live_handles().resolve_live(id).is_none());
                        assert!(matches!(
                            commands.recv().await,
                            Some(CtmpControlMessage::Cancel { .. })
                        ));
                        events
                            .send(CtmpStreamEvent::Cancelled { summary_json: None })
                            .await?;
                        status.changed().await?;
                        assert!(matches!(
                            &*status.borrow(),
                            PlaybackState::Interrupted(PlaybackInterruption {
                                progress: PlaybackProgress::Exact { char_offset: 0, .. },
                                ..
                            })
                        ));
                        continue;
                    }
                    events
                        .send(CtmpStreamEvent::StateUpdate {
                            type_name: "PlaybackState".into(),
                            payload_json: facet_json::to_string(&PlaybackState::Playing)?,
                        })
                        .await?;
                    status.changed().await?;
                    if mode == 1 {
                        drop(events);
                        status.changed().await?;
                        assert!(matches!(lease.state(), PlaybackState::Failed(_)));
                        continue;
                    }
                    let backend = async {
                        assert!(matches!(
                            commands.recv().await,
                            Some(CtmpControlMessage::Cancel { .. })
                        ));
                        let report = PlaybackInterruption {
                            progress: PlaybackProgress::Bounded {
                                last_completed_sentence_offset: 1,
                                estimated_char_offset: Some(2),
                            },
                            elapsed: Duration::ZERO,
                            spoken_prefix: Some("secret".into()),
                            remaining_text: Some("more".into()),
                            disclosure: Default::default(),
                        };
                        events
                            .send(CtmpStreamEvent::Cancelled {
                                summary_json: Some(facet_json::to_string(&report)?),
                            })
                            .await?;
                        eyre::Ok(())
                    };
                    let (r, b) = tokio::join!(lease.interrupt(Duration::from_secs(1)), backend);
                    b?;
                    let report = r?.redacted_for_caller(&CallerPrincipal::AnonymousAgent);
                    assert_eq!(report.disclosure, DisclosurePolicy::Hidden);
                    assert!(report.remaining_text.is_none() && report.spoken_prefix.is_none());
                    assert!(matches!(report.progress, PlaybackProgress::Bounded { .. }));
                }
                eyre::Ok(())
            })
            .await
    }
}
