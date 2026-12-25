use crate::CallerPrincipal;
use crate::CanonicalOperationArguments;
use crate::ExecutionOrigin;
use crate::OperationAuthorizationDecision;
use crate::OperationAuthorizationDecisionRequest;
use crate::OperationAuthorizationScopeContext;
use crate::OperationExecutionResultDisclosureAuthorizationDecisionRequest;
use crate::PresentedOperationArguments;
use crate::ResourceCapabilityGrant;
use crate::ResourceDescriptor;
use cloud_terrastodon_registry::FunctionKind;
use cloud_terrastodon_registry::FunctionTraitContract;
use cloud_terrastodon_registry::TransitiveActionSubspaceSnapshot;
use facet::Facet;
use jiff::Timestamp;

/// Unified authorization request evaluated by `ct` shell rules across both
/// command execution and model result-disclosure boundaries.
///
/// Common fields shared by both variants (`operation`, `origin`, `caller`,
/// `scope_context`, `subspace_snapshot`, `canonical_arguments`, etc.) can be
/// read directly via `$request.<field>`. Disclosure-only properties
/// (`outcome_kind`, `resolved_operation`, `command_line`, `stage_count`,
/// `hidden_content`, `estimated_tokens`) are accessed by narrowing with
/// `match ResultDisclosure` or gating with `$request | is ResultDisclosure`.
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
#[repr(u8)]
pub enum AuthorizationDecisionRequest {
    Execution(Box<OperationAuthorizationDecisionRequest>),
    ResultDisclosure(Box<OperationExecutionResultDisclosureAuthorizationDecisionRequest>),
}

cloud_terrastodon_registry::register_thing!(AuthorizationDecisionRequest);

cloud_terrastodon_registry::register_fn_ref!(
    AuthorizationDecisionRequest => bool,
    kind = FunctionKind::Projection,
    label = "read_only",
    trait_contract = FunctionTraitContract::Inherent,
    infallible = AuthorizationDecisionRequest::read_only,
);

cloud_terrastodon_registry::register_fn_ref!(
    AuthorizationDecisionRequest => Vec<String>,
    kind = FunctionKind::Projection,
    label = "account_selectors",
    trait_contract = FunctionTraitContract::Inherent,
    infallible = AuthorizationDecisionRequest::account_selectors,
);

cloud_terrastodon_registry::register_fn_ref!(
    AuthorizationDecisionRequest => Vec<String>,
    kind = FunctionKind::Projection,
    label = "tenant_selectors",
    trait_contract = FunctionTraitContract::Inherent,
    infallible = AuthorizationDecisionRequest::tenant_selectors,
);

cloud_terrastodon_registry::register_fn_ref!(
    AuthorizationDecisionRequest => CallerPrincipal,
    kind = FunctionKind::Projection,
    label = "effective_caller",
    trait_contract = FunctionTraitContract::Inherent,
    infallible = AuthorizationDecisionRequest::effective_caller,
);

cloud_terrastodon_registry::register_fn_ref!(
    AuthorizationDecisionRequest => bool,
    kind = FunctionKind::Projection,
    label = "is_execution",
    trait_contract = FunctionTraitContract::Inherent,
    infallible = AuthorizationDecisionRequest::is_execution,
);

cloud_terrastodon_registry::register_fn_ref!(
    AuthorizationDecisionRequest => bool,
    kind = FunctionKind::Projection,
    label = "is_result_disclosure",
    trait_contract = FunctionTraitContract::Inherent,
    infallible = AuthorizationDecisionRequest::is_result_disclosure,
);

impl From<OperationAuthorizationDecisionRequest> for AuthorizationDecisionRequest {
    fn from(value: OperationAuthorizationDecisionRequest) -> Self {
        Self::Execution(Box::new(value))
    }
}

impl From<OperationExecutionResultDisclosureAuthorizationDecisionRequest>
    for AuthorizationDecisionRequest
{
    fn from(value: OperationExecutionResultDisclosureAuthorizationDecisionRequest) -> Self {
        Self::ResultDisclosure(Box::new(value))
    }
}

impl AuthorizationDecisionRequest {
    pub fn execution(request: OperationAuthorizationDecisionRequest) -> Self {
        Self::Execution(Box::new(request))
    }

    pub fn result_disclosure(
        request: OperationExecutionResultDisclosureAuthorizationDecisionRequest,
    ) -> Self {
        Self::ResultDisclosure(Box::new(request))
    }

    pub const fn is_execution(&self) -> bool {
        matches!(self, Self::Execution(_))
    }

    pub const fn is_result_disclosure(&self) -> bool {
        matches!(self, Self::ResultDisclosure(_))
    }

    pub fn as_execution(&self) -> Option<&OperationAuthorizationDecisionRequest> {
        match self {
            Self::Execution(request) => Some(request),
            Self::ResultDisclosure(_) => None,
        }
    }

    pub fn as_result_disclosure(
        &self,
    ) -> Option<&OperationExecutionResultDisclosureAuthorizationDecisionRequest> {
        match self {
            Self::Execution(_) => None,
            Self::ResultDisclosure(request) => Some(request),
        }
    }

    pub fn read_only(&self) -> bool {
        match self {
            Self::Execution(request) => request.read_only(),
            Self::ResultDisclosure(request) => request.read_only(),
        }
    }

    pub fn account_selectors(&self) -> Vec<String> {
        match self {
            Self::Execution(request) => request.account_selectors(),
            Self::ResultDisclosure(request) => request.account_selectors(),
        }
    }

    pub fn tenant_selectors(&self) -> Vec<String> {
        match self {
            Self::Execution(request) => request.tenant_selectors(),
            Self::ResultDisclosure(request) => request.tenant_selectors(),
        }
    }

    pub fn effective_caller(&self) -> CallerPrincipal {
        match self {
            Self::Execution(request) => request.effective_caller(),
            Self::ResultDisclosure(request) => request.effective_caller(),
        }
    }

    pub fn operation(&self) -> &str {
        match self {
            Self::Execution(request) => &request.operation,
            Self::ResultDisclosure(request) => &request.operation,
        }
    }

    pub fn origin(&self) -> ExecutionOrigin {
        match self {
            Self::Execution(request) => request.origin,
            Self::ResultDisclosure(request) => request.origin,
        }
    }

    pub fn scope_context(&self) -> &OperationAuthorizationScopeContext {
        match self {
            Self::Execution(request) => &request.scope_context,
            Self::ResultDisclosure(request) => &request.scope_context,
        }
    }

    pub fn subspace_snapshot(&self) -> Option<&TransitiveActionSubspaceSnapshot> {
        match self {
            Self::Execution(request) => request.subspace_snapshot.as_ref(),
            Self::ResultDisclosure(request) => request.subspace_snapshot.as_ref(),
        }
    }

    pub fn canonical_arguments(&self) -> Option<&CanonicalOperationArguments> {
        match self {
            Self::Execution(request) => request.canonical_arguments.as_ref(),
            Self::ResultDisclosure(request) => request.canonical_arguments.as_ref(),
        }
    }

    pub fn presented_arguments(&self) -> Option<&PresentedOperationArguments> {
        match self {
            Self::Execution(request) => request.presented_arguments.as_ref(),
            Self::ResultDisclosure(request) => request.presented_arguments.as_ref(),
        }
    }

    pub fn resources(&self) -> &[ResourceDescriptor] {
        match self {
            Self::Execution(request) => &request.resources,
            Self::ResultDisclosure(request) => &request.resources,
        }
    }

    pub fn referenced_resources(&self) -> Vec<&ResourceDescriptor> {
        match self {
            Self::Execution(request) => request.referenced_resources().collect(),
            Self::ResultDisclosure(_) => Vec::new(),
        }
    }

    pub fn has_hidden_inputs(&self) -> bool {
        match self {
            Self::Execution(request) => request.has_hidden_inputs(),
            Self::ResultDisclosure(request) => request.has_hidden_inputs(),
        }
    }

    pub fn reviewed_file_grants(&self) -> Vec<ResourceCapabilityGrant> {
        match self {
            Self::Execution(request) => request.reviewed_file_grants(),
            Self::ResultDisclosure(_) => Vec::new(),
        }
    }

    pub fn revoked_denial(&self, now: Timestamp) -> Option<OperationAuthorizationDecision> {
        match self {
            Self::Execution(request) => request.revoked_denial(now),
            Self::ResultDisclosure(_) => None,
        }
    }

    pub fn resource_ask(
        &self,
        grants: &[ResourceCapabilityGrant],
    ) -> Option<OperationAuthorizationDecision> {
        match self {
            Self::Execution(request) => request.resource_ask(grants),
            Self::ResultDisclosure(_) => None,
        }
    }

    pub fn to_operation_request(&self) -> OperationAuthorizationDecisionRequest {
        match self {
            Self::Execution(request) => (**request).clone(),
            Self::ResultDisclosure(request) => request.to_operation_request(),
        }
    }
}
