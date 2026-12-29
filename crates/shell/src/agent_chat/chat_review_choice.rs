use crate::AgentApprovalRule;
use facet::Facet;

/// A decision at an interactive review. The enclosing event pins the call and gate revision.
#[derive(Clone, Debug, Facet)]
#[repr(u8)]
pub enum ChatReviewChoice {
    Retry,
    Run {
        /// Already covered by an explicit rule or permit from this review.
        granted: Vec<usize>,
        sharing: AgentApprovalRule,
        deferred: Vec<usize>,
    },
    Share,
    /// One human-approved disclosure of the full local denial diagnostic.
    ShareDenialRule,
    Deny {
        reason: Option<String>,
        stop: bool,
    },
}
