use crate::OperationAuthorizationAskDetails;
use crate::OperationAuthorizationDenyDetails;
use crate::OperationAuthorizationPermitDetails;
use facet::Facet;

/// Outcome returned by an [`crate::OperationAuthorizationPolicy`] for one
/// candidate operation invocation.
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum OperationAuthorizationDecision {
    /// Policy expresses no opinion and defers to other policies or defaults.
    Abstain,
    /// Operation is permitted under the returned permit details.
    Permit(Box<OperationAuthorizationPermitDetails>),
    /// Operation is denied and must not execute.
    Deny(OperationAuthorizationDenyDetails),
    /// Interactive approval is required before executing the operation.
    Ask(OperationAuthorizationAskDetails),
}

impl OperationAuthorizationDecision {
    /// Construct a permit decision without repeating boxing at call sites.
    pub fn permit(permit: OperationAuthorizationPermitDetails) -> Self {
        Self::Permit(Box::new(permit))
    }
}

cloud_terrastodon_registry::register_thing!(OperationAuthorizationDecision);
