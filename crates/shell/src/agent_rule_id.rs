use eyre::Report;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use std::fmt;
use std::str::FromStr;
use uuid::Uuid;

/// A stable ID for one rule and its subsequent revisions.
#[derive(Debug, Clone, Eq, PartialEq, Hash, Facet)]
#[facet(proxy = String)]
pub struct AgentRuleId(String);

impl AgentRuleId {
    const BUILT_IN_PREFIX: &str = "built-in:";

    pub(crate) fn generated() -> Self {
        Self(Uuid::new_v4().to_string())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub(crate) fn require_user_id(&self) -> Result<()> {
        ensure!(
            !self.0.starts_with(Self::BUILT_IN_PREFIX),
            "rule ID {self} uses the reserved built-in: prefix"
        );
        Ok(())
    }
}

impl FromStr for AgentRuleId {
    type Err = Report;

    fn from_str(value: &str) -> Result<Self> {
        let name = value.strip_prefix(Self::BUILT_IN_PREFIX).unwrap_or(value);
        ensure!(
            name.as_bytes()
                .first()
                .is_some_and(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
                && name.bytes().all(|byte| byte.is_ascii_lowercase()
                    || byte.is_ascii_digit()
                    || matches!(byte, b'-' | b'_' | b'.')),
            "rule IDs must start with a lowercase letter or digit and use lowercase ASCII letters, digits, hyphens, underscores, or dots"
        );
        Ok(Self(value.to_owned()))
    }
}

impl fmt::Display for AgentRuleId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl TryFrom<String> for AgentRuleId {
    type Error = Report;

    fn try_from(value: String) -> Result<Self> {
        value.parse()
    }
}

impl From<&AgentRuleId> for String {
    fn from(value: &AgentRuleId) -> Self {
        value.0.clone()
    }
}
