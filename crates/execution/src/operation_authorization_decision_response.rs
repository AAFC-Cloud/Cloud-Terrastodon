use crate::OperationAuthorizationDenyDetails;
use crate::OperationAuthorizationPermitDetails;
use crate::OperationAuthorizationScope;
use facet::Facet;

/// A recorded terminal authorization decision: either a permit or a denial.
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum OperationAuthorizationDecisionResponse {
    Permit(Box<OperationAuthorizationPermitDetails>),
    Deny(OperationAuthorizationDenyDetails),
}

impl OperationAuthorizationDecisionResponse {
    /// Construct a permit response without repeating boxing at call sites.
    pub fn permit(permit: OperationAuthorizationPermitDetails) -> Self {
        Self::Permit(Box::new(permit))
    }

    /// Return the scope over which this recorded decision applies.
    pub fn scope(&self) -> &OperationAuthorizationScope {
        match self {
            Self::Permit(permit) => &permit.scope,
            Self::Deny(deny) => &deny.scope,
        }
    }

    /// Return the canonical operation name governed by this recorded decision.
    pub fn operation(&self) -> &str {
        match self {
            Self::Permit(permit) => &permit.operation,
            Self::Deny(deny) => &deny.operation,
        }
    }

    /// Return whether this decision should be persisted across restarts.
    pub fn is_persistent(&self) -> bool {
        match self {
            Self::Permit(p) => p.is_persistent(),
            Self::Deny(d) => d.scope.is_persistent(),
        }
    }
}

cloud_terrastodon_registry::register_thing!(OperationAuthorizationDecisionResponse);
