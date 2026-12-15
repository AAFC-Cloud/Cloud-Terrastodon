use super::*;
use cloud_terrastodon_execution::ExecutionOrigin;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use std::io::Read;
use std::io::Seek;
use std::process::Command;
use std::process::Stdio;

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
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x08000000);
        }
        let mut diagnostics = tempfile::tempfile()?;
        let mut child = command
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
        for _ in 0..100 {
            if let Some(code) = child.try_wait()? {
                diagnostics.rewind()?;
                let mut bytes = Vec::new();
                diagnostics.take(8192).read_to_end(&mut bytes)?;
                eyre::bail!(
                    "Headless driver exited during startup ({code}). Inspect agent chat status {id}\n{}",
                    String::from_utf8_lossy(&bytes)
                );
            }
            if store.try_claim(id)?.is_none() {
                std::thread::spawn(move || {
                    let _ = child.wait();
                });
                return store.driver_status(id);
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        eyre::bail!("Driver startup unconfirmed. Inspect agent chat status {id} before retrying");
    }
}
cloud_terrastodon_registry::register_thing!(AgentChatDriverStartArgs);
cloud_terrastodon_registry::register_agent_command!(AgentChatDriverStartArgs, ask_by_default: true, effects = [Write]);
