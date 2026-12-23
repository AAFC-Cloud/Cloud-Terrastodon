use crate::provider_session::ProviderSession;
use cloud_terrastodon_execution::LiveHandle;
use std::sync::Arc;
use std::sync::Weak;
use tokio::time::Instant;
/// The per-mod mutex serializes transitions, never RPC execution.
#[derive(Default)]
pub(super) enum ProviderDaemon {
    #[default]
    Stopped,
    Starting,
    Ready(Arc<ProviderSession>, Instant),
    Draining(Arc<ProviderSession>),
    Revoked,
}
pub(super) type Handles = Vec<Weak<dyn LiveHandle>>;
