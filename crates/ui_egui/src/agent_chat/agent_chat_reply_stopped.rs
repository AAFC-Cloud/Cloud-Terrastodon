use std::error::Error;
use std::fmt;

/// The user denied an approval and ended the active Ollama turn.
#[derive(Debug)]
pub(super) struct AgentChatReplyStopped;

impl fmt::Display for AgentChatReplyStopped {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Reply stopped after approval was denied")
    }
}

impl Error for AgentChatReplyStopped {}
