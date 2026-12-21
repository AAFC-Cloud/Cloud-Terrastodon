use eyre::Report;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use std::fmt;
use std::str::FromStr;

/// Validated identifier for a reusable [`crate::CommandProfile`].
///
/// The reserved `built-in:active` selector follows the current profile.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Facet)]
#[facet(proxy = String)]
pub struct CommandProfileId(String);

impl CommandProfileId {
    /// Follow the active profile until a notebook or chat pins a named one.
    pub const ACTIVE: &str = "built-in:active";

    pub fn base() -> Self {
        Self("default".into())
    }

    pub fn follows_active(&self) -> bool {
        self.0 == Self::ACTIVE
    }

    pub fn require_named(&self) -> Result<()> {
        ensure!(
            !self.0.starts_with("built-in:"),
            "Choose a profile ID outside the reserved built-in: namespace"
        );
        Ok(())
    }

    /// Validate and construct a profile identifier.
    pub fn new(raw: impl Into<String>) -> Result<Self> {
        let value = raw.into();
        let trimmed = value.trim();
        ensure!(!trimmed.is_empty(), "command profile ID cannot be blank");
        ensure!(
            trimmed == value,
            "command profile ID `{value}` cannot contain leading or trailing whitespace"
        );
        ensure!(
            !value.starts_with('-'),
            "command profile ID `{value}` cannot start with a dash"
        );
        ensure!(
            trimmed
                .chars()
                .all(|ch| { ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | ':' | '.') }),
            "command profile ID `{value}` may only contain ASCII alphanumerics, `-`, `_`, `:`, or `.`"
        );
        // Old snapshots and event journals may still name retired presets.
        // They no longer grant reads or workspace operations.
        Ok(match value.as_str() {
            "built-in:read-only-core"
            | "built-in:read-only"
            | "built-in:strict-ask"
            | "built-in:manual"
            | "built-in:always-ask" => Self::default(),
            _ => Self(value),
        })
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Default for CommandProfileId {
    fn default() -> Self {
        Self(Self::ACTIVE.into())
    }
}

impl fmt::Display for CommandProfileId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl FromStr for CommandProfileId {
    type Err = Report;

    fn from_str(value: &str) -> Result<Self> {
        Self::new(value)
    }
}

impl TryFrom<String> for CommandProfileId {
    type Error = Report;

    fn try_from(value: String) -> Result<Self> {
        Self::new(value)
    }
}

impl From<&CommandProfileId> for String {
    fn from(value: &CommandProfileId) -> Self {
        value.0.clone()
    }
}

cloud_terrastodon_registry::register_thing!(CommandProfileId);
