use facet::Facet;

/// Actionable summary of mod updates and stale registrations in a catalogue snapshot.
#[derive(Debug, Clone, Default, PartialEq, Eq, Facet)]
pub struct ModAttentionSummary {
    /// Selected built-in mods whose active version belongs to an older Cloud Terrastodon build.
    pub builtin_updates: usize,
    /// Selected external mods with a newer present build ready to review and activate.
    pub external_updates: usize,
    /// Selected external mods whose files changed or disappeared and need discovery or repair.
    pub missing_selected_external: usize,
    /// Unselected absent registrations that can be pruned without affecting active or pending updates.
    pub prunable_builds: usize,
}

impl ModAttentionSummary {
    /// Returns whether any built-in or external mod requires user attention to update.
    pub const fn needs_update(&self) -> bool {
        self.builtin_updates > 0 || self.external_updates > 0 || self.missing_selected_external > 0
    }
}
