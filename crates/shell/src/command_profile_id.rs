use eyre::Report;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use std::fmt;
use std::str::FromStr;

/// Validated identifier for a reusable [`crate::CommandProfile`].
///
/// Built-in profiles use the `built-in:` prefix (for example
/// `built-in:read-only-core` and `built-in:strict-ask`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Facet)]
#[facet(proxy = String)]
pub struct CommandProfileId(String);

impl CommandProfileId {
    /// Default Agent profile: permits read-only subspaces plus core workspace
    /// utilities (`variable set`, `trace`/`debug`/`info`/`warn`/`error`,
    /// `agent chat rename`).
    pub const BUILT_IN_READ_ONLY_CORE: &str = "built-in:read-only-core";

    /// Default Human Notebook profile: permits read-only subspaces on manual
    /// Run while asking before writes unless granted in the hierarchy.
    pub const BUILT_IN_STRICT_ASK: &str = "built-in:strict-ask";

    /// Monotonic attenuation profile that asks before every operation while
    /// keeping explicit denials blocked.
    pub const BUILT_IN_ALWAYS_ASK: &str = "built-in:always-ask";

    /// Monotonic read-only profile that allows read-only subspaces and denies
    /// all write operations.
    pub const BUILT_IN_READ_ONLY: &str = "built-in:read-only";

    pub const BUILT_IN_MANUAL: &str = "built-in:manual";

    pub fn manual() -> Self {
        Self(Self::BUILT_IN_MANUAL.to_owned())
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
            trimmed
                .chars()
                .all(|ch| { ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | ':' | '.') }),
            "command profile ID `{value}` may only contain ASCII alphanumerics, `-`, `_`, `:`, or `.`"
        );
        Ok(Self(value))
    }

    pub fn built_in_read_only_core() -> Self {
        Self(Self::BUILT_IN_READ_ONLY_CORE.to_owned())
    }

    pub fn built_in_strict_ask() -> Self {
        Self(Self::BUILT_IN_STRICT_ASK.to_owned())
    }

    pub fn built_in_always_ask() -> Self {
        Self(Self::BUILT_IN_ALWAYS_ASK.to_owned())
    }

    pub fn built_in_read_only() -> Self {
        Self(Self::BUILT_IN_READ_ONLY.to_owned())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Default for CommandProfileId {
    fn default() -> Self {
        Self::built_in_read_only_core()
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
