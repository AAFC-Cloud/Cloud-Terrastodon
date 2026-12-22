use eyre::Report;
use eyre::Result;
use facet::Facet;
use std::fmt;
use std::str::FromStr;
use uuid::Uuid;

/// Identity of one policy check. Multiple checks can belong to the same
/// execution attempt, including a separate disclosure check.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Facet)]
#[facet(proxy = String)]
pub struct RuleCheckId(Uuid);

impl RuleCheckId {
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }

    pub fn short(self) -> String {
        format!("{:08x}", self.0.as_fields().0)
    }

    pub(crate) const fn legacy() -> Self {
        Self(Uuid::nil())
    }

    /// Keep links to old records stable across reads and compaction without
    /// rewriting the history file or depending on its current line numbers.
    pub(crate) fn resolve_legacy(&mut self, record: &[u8]) -> Result<()> {
        if self.0.is_nil() {
            *self = cloud_terrastodon_ctmp::digest(record)[..32].parse()?;
        }
        Ok(())
    }
}

impl Default for RuleCheckId {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Display for RuleCheckId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl FromStr for RuleCheckId {
    type Err = Report;

    fn from_str(value: &str) -> Result<Self> {
        Ok(Self(value.trim().parse()?))
    }
}

impl TryFrom<String> for RuleCheckId {
    type Error = Report;

    fn try_from(value: String) -> Result<Self> {
        value.parse()
    }
}

impl From<&RuleCheckId> for String {
    fn from(id: &RuleCheckId) -> Self {
        id.to_string()
    }
}

cloud_terrastodon_registry::register_thing!(RuleCheckId);
