use cloud_terrastodon_execution::ResourceCapabilityGrant;
use facet::Facet;
use std::num::NonZeroU64;

/// A matching standing rule contributes one decision. Only a permit has a use
/// budget. A review requirement cannot be submitted as an answer.
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
#[repr(u8)]
#[facet(deny_unknown_fields)]
pub enum RuleOutcome {
    Permit {
        rights: Vec<ResourceCapabilityGrant>,
        max_uses: Option<NonZeroU64>,
    },
    RequireReview,
    Deny {
        reason: String,
    },
}
