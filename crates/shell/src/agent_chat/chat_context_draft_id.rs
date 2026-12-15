use facet::Facet;
use std::fmt;
use std::str::FromStr;
use uuid::Uuid;

/// Stable identity for a detached context draft, independent of the chat revision it came from.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Facet)]
#[facet(proxy = String)]
pub struct ChatContextDraftId(Uuid);

impl Default for ChatContextDraftId {
    fn default() -> Self {
        Self(Uuid::new_v4())
    }
}

impl fmt::Display for ChatContextDraftId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "ctxdraft-{}", self.0)
    }
}

impl FromStr for ChatContextDraftId {
    type Err = eyre::Report;

    fn from_str(value: &str) -> eyre::Result<Self> {
        Ok(Self(
            value
                .strip_prefix("ctxdraft-")
                .ok_or_else(|| eyre::eyre!("Expected ctxdraft-<uuid>"))?
                .parse()?,
        ))
    }
}

impl TryFrom<String> for ChatContextDraftId {
    type Error = eyre::Report;

    fn try_from(value: String) -> eyre::Result<Self> {
        value.parse()
    }
}

impl From<&ChatContextDraftId> for String {
    fn from(id: &ChatContextDraftId) -> Self {
        id.to_string()
    }
}
