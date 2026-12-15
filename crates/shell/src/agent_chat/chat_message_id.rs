use facet::Facet;
use std::fmt;
use std::str::FromStr;
use uuid::Uuid;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Facet)]
#[facet(proxy = String)]
pub struct ChatMessageId(Uuid);

impl Default for ChatMessageId {
    fn default() -> Self {
        Self(Uuid::new_v4())
    }
}
impl fmt::Display for ChatMessageId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "msg-{}", self.0)
    }
}
impl FromStr for ChatMessageId {
    type Err = eyre::Report;
    fn from_str(value: &str) -> eyre::Result<Self> {
        Ok(Self(
            value
                .strip_prefix("msg-")
                .ok_or_else(|| eyre::eyre!("Expected msg-<uuid>"))?
                .parse()?,
        ))
    }
}
impl TryFrom<String> for ChatMessageId {
    type Error = eyre::Report;
    fn try_from(value: String) -> eyre::Result<Self> {
        value.parse()
    }
}
impl From<&ChatMessageId> for String {
    fn from(id: &ChatMessageId) -> Self {
        id.to_string()
    }
}
