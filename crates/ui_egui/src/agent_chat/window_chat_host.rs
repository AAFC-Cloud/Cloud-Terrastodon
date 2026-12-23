use super::agent_chat_account_sign_in::AgentChatAccountSignIn;
use super::agent_chat_tool_logs::AgentChatToolLogs;
use super::chat_update::ChatUpdate;
use cloud_terrastodon_auth::CredentialAuthenticationProvider;
use cloud_terrastodon_auth_cli::AgentAccountSignIn;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_shell::AgentChatThreadId;
use cloud_terrastodon_shell::agent_chat::ChatCallId;
use cloud_terrastodon_shell::agent_chat::ChatHost;
use eframe::egui::Context;
use eyre::Result;
use eyre::eyre;
use std::sync::Arc;
use tokio::sync::mpsc;
use tokio::sync::oneshot;
use tokio::sync::watch;

pub(super) struct WindowChatHost {
    pub id: AgentChatThreadId,
    pub ctx: Context,
    pub authentication: watch::Receiver<Arc<CredentialAuthenticationProvider>>,
    pub updates: mpsc::UnboundedSender<ChatUpdate>,
}
impl WindowChatHost {
    fn send(&self, event: ChatUpdate) {
        let _ = self.updates.send(event);
        self.ctx.request_repaint();
    }
    pub(super) async fn refresh_authentication(
        &self,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<CloudTerrastodonExecutor> {
        let mut receiver = self.authentication.clone();
        loop {
            let provider = receiver.borrow_and_update().clone();
            if !provider.is_closed() {
                return executor.with_authentication(provider);
            }
            // Wait cancellably while an in-flight account operation completes
            // close_and_drain and publishes its replacement provider.
            let changed = tokio::select! {
                biased;
                () = executor.cancellation().cancelled() => {
                    executor.cancellation().bail_if_cancelled()?;
                    return executor.with_authentication(provider);
                }
                result = receiver.changed() => result,
            };
            if changed.is_err() {
                return executor.with_authentication(provider);
            }
        }
    }
}
impl ChatHost for WindowChatHost {
    fn refresh<'a>(
        &'a self,
        executor: &'a CloudTerrastodonExecutor,
    ) -> ExecutionFuture<'a, CloudTerrastodonExecutor> {
        Box::pin(self.refresh_authentication(executor))
    }
    fn assistant_delta(&self, request: u64, text: &str) {
        if !text.is_empty() {
            self.send(ChatUpdate::Delta(self.id, request, text.to_owned()));
        }
    }
    fn tool_span(&self, call: ChatCallId) -> tracing::Span {
        let run = AgentChatToolLogs::next_run_id();
        self.send(ChatUpdate::Started(call, run));
        AgentChatToolLogs::span(run)
    }
    fn tool_finished(&self, call: ChatCallId) {
        self.send(ChatUpdate::Finished(call))
    }
    fn tool_error(&self, call: ChatCallId, error: &eyre::Report) {
        self.send(ChatUpdate::Diagnostic(call, format!("{error:?}")))
    }
    fn sign_in(&self, sign_in: AgentAccountSignIn) -> ExecutionFuture<'_, ()> {
        Box::pin(async move {
            let (started, ack) = oneshot::channel();
            self.send(ChatUpdate::SignIn(AgentChatAccountSignIn {
                sign_in,
                started,
            }));
            ack.await?.map_err(|message| eyre!(message))
        })
    }
}
