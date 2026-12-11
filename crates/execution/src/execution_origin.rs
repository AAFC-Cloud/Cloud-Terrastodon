use facet::Facet;
use std::fmt;

/// Who initiated a command and whose selection rules apply to it.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum ExecutionOrigin {
    User,
    Agent,
}

impl ExecutionOrigin {
    /// Human-facing principal label used in authorization views and diagnostics.
    pub const fn label(self) -> &'static str {
        match self {
            Self::User => "Human",
            Self::Agent => "Agent",
        }
    }
}

impl fmt::Display for ExecutionOrigin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::User => "user",
            Self::Agent => "agent",
        })
    }
}

cloud_terrastodon_registry::register_thing!(ExecutionOrigin);
