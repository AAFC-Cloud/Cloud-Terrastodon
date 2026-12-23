use super::agent_chat_account_sign_in::AgentChatAccountSignIn;
use cloud_terrastodon_shell::AgentChatThreadId;
use cloud_terrastodon_shell::agent_chat::ChatCallId;
pub(super) enum ChatUpdate {
    Delta(AgentChatThreadId, u64, String),
    Diagnostic(ChatCallId, String),
    Started(ChatCallId, u64),
    Finished(ChatCallId),
    SignIn(AgentChatAccountSignIn),
}
