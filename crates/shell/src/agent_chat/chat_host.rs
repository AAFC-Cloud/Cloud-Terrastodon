use super::ChatCallId;
use cloud_terrastodon_auth_cli::AgentAccountSignIn;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;

/// Optional live effects of a driver. The journal remains authoritative for decisions.
pub trait ChatHost: Sync {
    fn assistant_delta(&self, request: u64, text: &str);
    fn tool_span(&self, call: ChatCallId) -> tracing::Span;
    fn tool_finished(&self, call: ChatCallId);
    fn tool_error(&self, call: ChatCallId, error: &eyre::Report);
    fn refresh<'a>(
        &'a self,
        executor: &'a CloudTerrastodonExecutor,
    ) -> ExecutionFuture<'a, CloudTerrastodonExecutor>;
    fn sign_in(&self, sign_in: AgentAccountSignIn) -> ExecutionFuture<'_, ()>;
}
