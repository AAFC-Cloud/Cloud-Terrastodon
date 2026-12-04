use eyre::Report;
use eyre::eyre;
use facet::Facet;
use std::fmt;
use std::str::FromStr;

/// The user's decision policy for an agent tool, command, or result.
#[derive(Debug, Clone, Copy, Eq, PartialEq, Facet)]
#[facet(proxy = String)]
#[repr(u8)]
pub enum AgentApprovalRule {
    Ask,
    Allow,
    Deny,
}

impl AgentApprovalRule {
    pub const ALL: [Self; 3] = [Self::Ask, Self::Allow, Self::Deny];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Ask => "Ask",
            Self::Allow => "Always allow",
            Self::Deny => "Deny",
        }
    }
}

impl fmt::Display for AgentApprovalRule {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Ask => "ask",
            Self::Allow => "allow",
            Self::Deny => "deny",
        })
    }
}

impl FromStr for AgentApprovalRule {
    type Err = Report;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "ask" => Ok(Self::Ask),
            "permit" | "allow" => Ok(Self::Allow),
            "deny" => Ok(Self::Deny),
            _ => Err(eyre!("approval rule must be ask, allow (permit), or deny")),
        }
    }
}

impl TryFrom<String> for AgentApprovalRule {
    type Error = Report;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        value.parse()
    }
}

impl From<&AgentApprovalRule> for String {
    fn from(value: &AgentApprovalRule) -> Self {
        value.to_string()
    }
}
