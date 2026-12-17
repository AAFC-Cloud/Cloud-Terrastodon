use facet::Facet;
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum PlaybackState {
    Queued,
    Playing,
    Paused,
    Completed,
    Interrupted(PlaybackInterruption),
    Failed(String),
}
use super::PlaybackInterruption;
cloud_terrastodon_registry::register_thing!(PlaybackState);
