use facet::Facet;

/// The human's decision after inspecting a rule revision.
#[derive(Debug, Clone, Copy, Eq, PartialEq, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum SafetyRuleReviewDecision {
    Enable,
    KeepDisabled,
    Delete,
}
