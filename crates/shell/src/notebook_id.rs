use crate::AgentChatThreadId;
use eyre::Report;
use eyre::Result;
use facet::Facet;
use std::fmt;
use std::str::FromStr;
use uuid::Uuid;

/// Stable unique identifier for a persisted Cloud Terrastodon Notebook.
#[derive(Debug, Clone, Copy, Eq, PartialEq, PartialOrd, Ord, Hash, Facet)]
#[facet(proxy = String)]
pub struct NotebookId(Uuid);

impl NotebookId {
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }

    pub fn from_uuid(uuid: Uuid) -> Self {
        Self(uuid)
    }

    pub fn as_uuid(self) -> Uuid {
        self.0
    }

    /// Derive the paired Agent Chat thread identifier sharing this Notebook's identity.
    pub fn to_chat_thread_id(self) -> Result<AgentChatThreadId> {
        format!("chat-{}", self.0).parse()
    }
}

impl Default for NotebookId {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Display for NotebookId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

impl FromStr for NotebookId {
    type Err = Report;

    fn from_str(value: &str) -> Result<Self> {
        Ok(Self(value.trim().parse()?))
    }
}

impl TryFrom<String> for NotebookId {
    type Error = Report;

    fn try_from(value: String) -> Result<Self> {
        value.parse()
    }
}

impl From<&NotebookId> for String {
    fn from(value: &NotebookId) -> Self {
        value.to_string()
    }
}

cloud_terrastodon_registry::register_thing!(NotebookId);
