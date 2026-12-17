use facet::Facet;
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]

pub struct PlaybackInterruption {
    pub progress: PlaybackProgress,
    pub elapsed: Duration,
    #[facet(default)]
    pub spoken_prefix: Option<String>,
    #[facet(default)]
    pub remaining_text: Option<String>,
    #[facet(default)]
    pub disclosure: DisclosurePolicy,
}
use super::PlaybackProgress;
use cloud_terrastodon_execution::CallerPrincipal;
use cloud_terrastodon_execution::DisclosurePolicy;
use std::time::Duration;
impl PlaybackInterruption {
    pub fn redacted_for_caller(&self, caller: &CallerPrincipal) -> Self {
        let mut report = self.clone();
        if self.disclosure == DisclosurePolicy::Hidden && !caller.is_human() {
            report.spoken_prefix = None;
            report.remaining_text = None;
        }
        report
    }
}
cloud_terrastodon_registry::register_thing!(PlaybackInterruption);
