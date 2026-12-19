use super::chat_driver_startup::ChatDriverStartup;
use super::*;
use cloud_terrastodon_execution::ExecutionOrigin;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use std::process::Stdio;
use tokio::process::Command;

/// Start a persistent headless driver for a chat. Pause the chat to release it.
#[derive(Debug, Facet)]
pub struct AgentChatDriverStartArgs {
    #[facet(figue::positional)]
    pub chat_id: crate::AgentChatThreadId,
}
impl AgentChatDriverStartArgs {
    pub(super) async fn start(
        self,
        store: &ChatStore,
        origin: ExecutionOrigin,
    ) -> Result<ChatDriverStatus> {
        ensure!(
            origin == ExecutionOrigin::User,
            "Starting an independent CT process requires a user invocation"
        );
        let id = self.chat_id;
        let snapshot = store.snapshot(id)?;
        ensure!(
            !snapshot.status.paused && snapshot.driver.is_none(),
            "Resume or release the notebook before starting a host"
        );
        ensure!(store.try_claim(id)?.is_some(), "A driver already owns {id}");
        let mut command = Command::new(std::env::current_exe()?);
        #[cfg(windows)]
        command.creation_flags(0x08000000);
        let diagnostics = tempfile::tempfile()?;
        let child = command
            .args([
                "agent",
                "chat",
                "wait",
                &id.to_string(),
                "--follow",
                "--no-yield",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(diagnostics.try_clone()?)
            .spawn()?;
        ChatDriverStartup::confirm(child, store, id, diagnostics).await
    }
}
cloud_terrastodon_registry::register_thing!(AgentChatDriverStartArgs);
cloud_terrastodon_registry::register_agent_command!(AgentChatDriverStartArgs, ask_by_default: true, effects = [Write]);
