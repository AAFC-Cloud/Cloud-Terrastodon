use std::error::Error;
use std::fmt;

/// The user denied an approval and ended the active Ollama turn.
#[derive(Debug, Clone, Default)]
pub(super) struct AgentChatReplyStopped {
    pub reason: Option<String>,
}

impl fmt::Display for AgentChatReplyStopped {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.reason {
            Some(reason) => write!(
                formatter,
                "Reply stopped after approval was denied: {reason}"
            ),
            None => formatter.write_str("Reply stopped after approval was denied"),
        }
    }
}

impl Error for AgentChatReplyStopped {}
