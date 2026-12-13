use facet::Facet;

/// What the active Agent Chat turn should do after a denial is submitted.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub(super) enum AgentChatDenyFollowUp {
    /// Return the denial to the model and let the turn continue.
    #[default]
    ContinueTurn,
    /// Stop the current assistant reply immediately.
    StopReply,
}
