use cloud_terrastodon_registry::ActionSubspace;
use facet::Facet;

/// Execution modes for reading or updating Agent Chat approval settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Facet)]
#[repr(u8)]
pub enum OllamaApprovalsSettingsSubspace {
    /// Inspect saved Agent Chat settings without modifying them (omit update flags).
    Show,
    /// Persist updated Agent Chat settings.
    Update,
}

impl ActionSubspace for OllamaApprovalsSettingsSubspace {}
