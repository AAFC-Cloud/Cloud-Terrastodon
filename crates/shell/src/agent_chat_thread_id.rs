use eyre::Result;
use facet::Facet;
use std::fmt;
use std::str::FromStr;
use uuid::Uuid;

/// A stable identity for one live Agent Chat thread.
#[derive(Debug, Clone, Copy, Eq, PartialEq, Hash, Facet)]
#[facet(proxy = String)]
pub struct AgentChatThreadId(Uuid);

impl AgentChatThreadId {
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }
}

impl Default for AgentChatThreadId {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Display for AgentChatThreadId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "chat-{}", self.0)
    }
}

impl FromStr for AgentChatThreadId {
    type Err = eyre::Report;

    fn from_str(value: &str) -> Result<Self> {
        let uuid = value
            .strip_prefix("chat-")
            .ok_or_else(|| eyre::eyre!("Expected chat-<uuid>"))?;
        Ok(Self(uuid.parse()?))
    }
}

impl TryFrom<String> for AgentChatThreadId {
    type Error = eyre::Report;

    fn try_from(value: String) -> Result<Self> {
        value.parse()
    }
}

impl From<&AgentChatThreadId> for String {
    fn from(value: &AgentChatThreadId) -> Self {
        value.to_string()
    }
}
