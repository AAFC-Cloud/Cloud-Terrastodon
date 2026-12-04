use eyre::Result;
use eyre::ensure;
use facet::Facet;
use std::fmt;
use std::str::FromStr;

/// A nonempty, single-line Agent Chat title that can be displayed as a label.
#[derive(Debug, Clone, Eq, PartialEq, Facet)]
#[facet(proxy = String)]
pub struct AgentChatThreadTitle(String);

impl AgentChatThreadTitle {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl FromStr for AgentChatThreadTitle {
    type Err = eyre::Report;

    fn from_str(value: &str) -> Result<Self> {
        ensure!(
            !value.chars().any(|character| {
                character.is_control() || matches!(character, '\u{2028}' | '\u{2029}')
            }),
            "a chat title must be a single line without control characters"
        );
        let title = value.trim();
        ensure!(!title.is_empty(), "a chat title must not be empty");
        Ok(Self(title.to_owned()))
    }
}

impl fmt::Display for AgentChatThreadTitle {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl TryFrom<String> for AgentChatThreadTitle {
    type Error = eyre::Report;

    fn try_from(value: String) -> Result<Self> {
        value.parse()
    }
}

impl From<&AgentChatThreadTitle> for String {
    fn from(value: &AgentChatThreadTitle) -> Self {
        value.0.clone()
    }
}
