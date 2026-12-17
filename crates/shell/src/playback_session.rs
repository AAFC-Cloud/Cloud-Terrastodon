use super::PlaybackProgress;
use super::PlaybackState;
use cloud_terrastodon_execution::DisclosurePolicy;
use cloud_terrastodon_execution::ValueProvenance;
use eyre::Result;
use eyre::ensure;
#[test]
fn pause_and_interrupt() -> Result<()> {
    use PlaybackState::*;
    let mut session = PlaybackSession::new(ValueProvenance::new());
    assert!(session.transition(Paused).is_err());
    session.transition(Playing)?;
    session.transition(Paused)?;
    session.transition(Playing)?;
    session.transition(Interrupted(crate::PlaybackInterruption {
        progress: PlaybackProgress::Unknown,
        elapsed: std::time::Duration::ZERO,
        spoken_prefix: None,
        remaining_text: None,
        disclosure: Default::default(),
    }))?;
    assert!(session.transition(Completed).is_err());
    assert!(matches!(session.state(),Interrupted(r) if r.progress==PlaybackProgress::Unknown));
    Ok(())
}

/// Only validated transitions can replace a state. Terminal reports retain the input disclosure ceiling.
pub struct PlaybackSession {
    state: PlaybackState,
    input: ValueProvenance,
}
impl PlaybackSession {
    pub fn new(input: ValueProvenance) -> Self {
        Self {
            state: PlaybackState::Queued,
            input,
        }
    }
    pub fn state(&self) -> &PlaybackState {
        &self.state
    }
    pub fn transition(&mut self, mut next: PlaybackState) -> Result<()> {
        use PlaybackState::*;
        ensure!(
            matches!(
                (&self.state, &next),
                (Queued, Playing | Interrupted(_) | Failed(_))
                    | (Playing, Paused | Completed | Interrupted(_) | Failed(_))
                    | (Paused, Playing | Interrupted(_) | Failed(_))
            ),
            "invalid playback transition"
        );
        if let Interrupted(report) = &mut next {
            if self.input.has_hidden_content() {
                report.disclosure = DisclosurePolicy::Hidden;
            }
            if self.state == Queued {
                report.progress = PlaybackProgress::Exact {
                    char_offset: 0,
                    word_index: None,
                };
                report.spoken_prefix = None;
            }
        }
        self.state = next;
        Ok(())
    }
}
