use super::agent_chat_account_sign_in::AgentChatAccountSignIn;
use super::agent_chat_tool_logs::AgentChatToolLogs;
use super::chat_update::ChatUpdate;
use cloud_terrastodon_shell::AgentChatThreadId;
use cloud_terrastodon_shell::agent_chat::ChatCallId;
use std::collections::HashMap;
use std::collections::HashSet;
use teamy_tracing::DiagnosticReport;
use teamy_tracing::capture::LogBuffer;
use tokio::sync::mpsc;

/// The tool spans must be drained before the global capture is acknowledged,
/// even if a different tab is visible.
pub(super) struct ChatUpdates {
    pub sender: mpsc::UnboundedSender<ChatUpdate>,
    receiver: mpsc::UnboundedReceiver<ChatUpdate>,
    pub previews: HashMap<AgentChatThreadId, (u64, String)>,
    pub errors: HashMap<ChatCallId, DiagnosticReport>,
    pub logs: HashMap<ChatCallId, AgentChatToolLogs>,
    active: HashSet<ChatCallId>,
    cursor: usize,
}
impl Default for ChatUpdates {
    fn default() -> Self {
        let (sender, receiver) = mpsc::unbounded_channel();
        Self {
            sender,
            receiver,
            previews: Default::default(),
            errors: Default::default(),
            logs: Default::default(),
            active: Default::default(),
            cursor: 0,
        }
    }
}
impl ChatUpdates {
    pub fn poll(&mut self, capture: &LogBuffer) -> Vec<AgentChatAccountSignIn> {
        let mut requests = vec![];
        while let Ok(update) = self.receiver.try_recv() {
            match update {
                ChatUpdate::SignIn(r) => requests.push(r),
                ChatUpdate::Started(call, run) => {
                    self.active.insert(call);
                    self.logs
                        .insert(call, AgentChatToolLogs::new(run, self.cursor));
                }
                ChatUpdate::Finished(call) => {
                    self.active.remove(&call);
                    if let Some(log) = self.logs.get_mut(&call) {
                        log.poll(capture, true);
                    }
                }
                ChatUpdate::Diagnostic(call, text) => {
                    self.errors
                        .insert(call, DiagnosticReport::new(eyre::eyre!(text)));
                }
                ChatUpdate::Delta(id, rev, text) => {
                    let preview = self.previews.entry(id).or_default();
                    if preview.0 != rev {
                        *preview = (rev, String::new());
                    }
                    preview.1.push_str(&text);
                }
            }
        }
        for call in &self.active {
            if let Some(log) = self.logs.get_mut(call) {
                log.poll(capture, false);
            }
        }
        capture.records_since(&mut self.cursor);
        requests
    }
}
