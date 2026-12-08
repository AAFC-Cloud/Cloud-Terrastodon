use crate::CanonicalOperationArguments;
use crate::ExecutionOrigin;
use crate::OperationAuthorizationPermitDetails;
use crate::OperationAuthorizationScopeContext;
use crate::PresentedOperationArguments;
use cloud_terrastodon_registry::TransitiveActionSubspaceSnapshot;
use facet::Facet;

/// Invocation metadata evaluated by an [`crate::OperationAuthorizationPolicy`]
/// before an operation executes.
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
pub struct OperationAuthorizationDecisionRequest {
    pub operation: String,
    #[facet(default)]
    pub argument_shapes: Vec<String>,
    #[facet(default)]
    pub canonical_arguments: Option<CanonicalOperationArguments>,
    #[facet(default)]
    pub presented_arguments: Option<PresentedOperationArguments>,
    #[facet(default)]
    pub subspace_snapshot: Option<TransitiveActionSubspaceSnapshot>,
    pub origin: ExecutionOrigin,
    #[facet(default)]
    pub scope_context: OperationAuthorizationScopeContext,
    #[facet(default)]
    pub parent_permit: Option<Box<OperationAuthorizationPermitDetails>>,
}

cloud_terrastodon_registry::register_thing!(OperationAuthorizationDecisionRequest);
