use facet::Facet;
use std::fmt;
use std::str::FromStr;
use uuid::Uuid;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Facet)]
#[facet(proxy = String)]
pub struct ChatCallId(Uuid);

impl Default for ChatCallId {
    fn default() -> Self {
        Self(Uuid::new_v4())
    }
}
impl fmt::Display for ChatCallId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "call-{}", self.0)
    }
}
impl FromStr for ChatCallId {
    type Err = eyre::Report;
    fn from_str(value: &str) -> eyre::Result<Self> {
        Ok(Self(
            value
                .strip_prefix("call-")
                .ok_or_else(|| eyre::eyre!("Expected call-<uuid>"))?
                .parse()?,
        ))
    }
}
impl TryFrom<String> for ChatCallId {
    type Error = eyre::Report;
    fn try_from(value: String) -> eyre::Result<Self> {
        value.parse()
    }
}
impl From<&ChatCallId> for String {
    fn from(id: &ChatCallId) -> Self {
        id.to_string()
    }
}
