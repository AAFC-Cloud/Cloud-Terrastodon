use crate::CallerPrincipal;
use crate::CanonicalOperationArguments;
use crate::ExecutionOrigin;
use crate::FieldProvenancePath;
use crate::OperationAuthorizationDecisionRequest;
use crate::OperationAuthorizationPermitDetails;
use crate::OperationAuthorizationScopeContext;
use crate::PipelineInputAuthorization;
use crate::PresentedOperationArguments;
use crate::ResourceDescriptor;
use crate::ResultDisclosureOutcomeKind;
use crate::ValueProvenance;
use cloud_terrastodon_registry::FunctionKind;
use cloud_terrastodon_registry::FunctionTraitContract;
use cloud_terrastodon_registry::TransitiveActionSubspaceSnapshot;
use facet::Facet;
use facet_value::Value;
use std::collections::BTreeMap;

/// Invocation and outcome metadata evaluated by authorization rules before
/// sharing a command's output or diagnostic with a model.
///
/// Retains every common field from [`OperationAuthorizationDecisionRequest`]
/// with identical names and types so rule expressions can read shared fields
/// directly on [`crate::AuthorizationDecisionRequest`].
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct OperationExecutionResultDisclosureAuthorizationDecisionRequest {
    #[facet(default)]
    pub caller: Option<CallerPrincipal>,
    #[facet(default)]
    pub argument_provenance: BTreeMap<FieldProvenancePath, ValueProvenance>,
    #[facet(default)]
    pub pipeline_input: Option<PipelineInputAuthorization>,
    #[facet(default)]
    pub resources: Vec<ResourceDescriptor>,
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
    /// Whether the disclosed content came from normal output, a runtime error, or a prepare/parse error.
    #[facet(default)]
    pub outcome_kind: ResultDisclosureOutcomeKind,
    /// Canonical operation name when a registered command resolved, even if argument parsing failed.
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub resolved_operation: Option<String>,
    /// Raw shell expression attempted by the model, when non-hidden.
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub command_line: Option<String>,
    /// Number of prepared shell stages associated with the tool call (0 on parse/prepare rejections).
    #[facet(default)]
    pub stage_count: usize,
    /// Whether the result or its provenance carries hidden content that cannot be disclosed.
    #[facet(default)]
    pub hidden_content: bool,
    /// Estimated token size of the candidate disclosure text, when known.
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub estimated_tokens: Option<u64>,
}

cloud_terrastodon_registry::register_thing!(
    OperationExecutionResultDisclosureAuthorizationDecisionRequest
);

cloud_terrastodon_registry::register_fn_ref!(
    OperationExecutionResultDisclosureAuthorizationDecisionRequest => bool,
    kind = FunctionKind::Projection,
    label = "read_only",
    trait_contract = FunctionTraitContract::Inherent,
    infallible = OperationExecutionResultDisclosureAuthorizationDecisionRequest::read_only,
);

cloud_terrastodon_registry::register_fn_ref!(
    OperationExecutionResultDisclosureAuthorizationDecisionRequest => Vec<String>,
    kind = FunctionKind::Projection,
    label = "account_selectors",
    trait_contract = FunctionTraitContract::Inherent,
    infallible = OperationExecutionResultDisclosureAuthorizationDecisionRequest::account_selectors,
);

cloud_terrastodon_registry::register_fn_ref!(
    OperationExecutionResultDisclosureAuthorizationDecisionRequest => Vec<String>,
    kind = FunctionKind::Projection,
    label = "tenant_selectors",
    trait_contract = FunctionTraitContract::Inherent,
    infallible = OperationExecutionResultDisclosureAuthorizationDecisionRequest::tenant_selectors,
);

cloud_terrastodon_registry::register_fn_ref!(
    OperationExecutionResultDisclosureAuthorizationDecisionRequest => CallerPrincipal,
    kind = FunctionKind::Projection,
    label = "effective_caller",
    trait_contract = FunctionTraitContract::Inherent,
    infallible = OperationExecutionResultDisclosureAuthorizationDecisionRequest::effective_caller,
);

impl OperationExecutionResultDisclosureAuthorizationDecisionRequest {
    /// Synthetic operation identifier used when no registered command resolved
    /// before shell parsing or preparation failed.
    pub const UNRESOLVED_PREPARE_OPERATION: &'static str = "cloud_terrastodon_shell::prepare_error";

    /// Build a result-disclosure request from an execution request and outcome details.
    pub fn from_execution_request(
        request: OperationAuthorizationDecisionRequest,
        outcome_kind: ResultDisclosureOutcomeKind,
        command_line: Option<String>,
        stage_count: usize,
        hidden_content: bool,
        estimated_tokens: Option<u64>,
    ) -> Self {
        let resolved_operation = Some(request.operation.clone());
        Self {
            caller: request.caller,
            argument_provenance: request.argument_provenance,
            pipeline_input: request.pipeline_input,
            resources: request.resources,
            operation: request.operation,
            argument_shapes: request.argument_shapes,
            canonical_arguments: request.canonical_arguments,
            presented_arguments: request.presented_arguments,
            subspace_snapshot: request.subspace_snapshot,
            origin: request.origin,
            scope_context: request.scope_context,
            parent_permit: request.parent_permit,
            outcome_kind,
            resolved_operation,
            command_line,
            stage_count,
            hidden_content,
            estimated_tokens,
        }
    }

    /// Build a result-disclosure request for a 0-stage parse or preparation rejection,
    /// retaining the resolved command's static operation name and effect snapshot when known.
    pub fn prepare_error(
        origin: ExecutionOrigin,
        scope_context: OperationAuthorizationScopeContext,
        resolved_operation: Option<String>,
        subspace_snapshot: Option<TransitiveActionSubspaceSnapshot>,
        command_line: Option<String>,
        estimated_tokens: Option<u64>,
    ) -> Self {
        let operation = resolved_operation
            .clone()
            .unwrap_or_else(|| Self::UNRESOLVED_PREPARE_OPERATION.to_owned());
        Self {
            caller: None,
            argument_provenance: BTreeMap::new(),
            pipeline_input: None,
            resources: Vec::new(),
            operation,
            argument_shapes: Vec::new(),
            canonical_arguments: None,
            presented_arguments: None,
            subspace_snapshot,
            origin,
            scope_context,
            parent_permit: None,
            outcome_kind: ResultDisclosureOutcomeKind::PrepareError,
            resolved_operation,
            command_line,
            stage_count: 0,
            hidden_content: false,
            estimated_tokens,
        }
    }

    /// Project back to the shared execution-request record shape for history logging and permits.
    pub fn to_operation_request(&self) -> OperationAuthorizationDecisionRequest {
        OperationAuthorizationDecisionRequest {
            caller: self.caller.clone(),
            argument_provenance: self.argument_provenance.clone(),
            pipeline_input: self.pipeline_input.clone(),
            resources: self.resources.clone(),
            operation: self.operation.clone(),
            argument_shapes: self.argument_shapes.clone(),
            canonical_arguments: self.canonical_arguments.clone(),
            presented_arguments: self.presented_arguments.clone(),
            subspace_snapshot: self.subspace_snapshot.clone(),
            origin: self.origin,
            scope_context: self.scope_context.clone(),
            parent_permit: self.parent_permit.clone(),
        }
    }

    /// A disclosure request with an unknown effect tree cannot be approved as read-only.
    pub fn read_only(&self) -> bool {
        self.subspace_snapshot
            .as_ref()
            .is_some_and(TransitiveActionSubspaceSnapshot::is_read_only)
    }

    /// The explicit account and its verified aliases, when known.
    pub fn account_selectors(&self) -> Vec<String> {
        self.identity_selectors("account")
    }

    /// The explicit tenant and its verified aliases, when known.
    pub fn tenant_selectors(&self) -> Vec<String> {
        self.identity_selectors("tenant")
    }

    fn identity_selectors(&self, name: &str) -> Vec<String> {
        let mut selectors = Vec::new();
        if let Some(canonical) = self
            .canonical_arguments
            .as_ref()
            .and_then(|args| args.as_value().as_object())
            .and_then(|fields| fields.get(name))
            .and_then(Value::as_string)
        {
            selectors.push(canonical.as_str().to_owned());
            if let Some(slot) = self
                .presented_arguments
                .as_ref()
                .and_then(|args| args.slot(&[name]))
                && slot.canonical_value == canonical.as_str()
            {
                selectors.extend(
                    slot.choices
                        .iter()
                        .filter(|c| !c.is_canonical)
                        .map(|c| c.value.clone()),
                );
            }
        }
        selectors
    }

    pub fn effective_caller(&self) -> CallerPrincipal {
        if let Some(caller) = &self.caller {
            return caller.clone();
        }
        CallerPrincipal::from_scope(self.origin, &self.scope_context)
    }

    pub fn has_hidden_inputs(&self) -> bool {
        self.hidden_content
            || self
                .argument_provenance
                .values()
                .any(ValueProvenance::has_hidden_content)
            || self
                .pipeline_input
                .as_ref()
                .is_some_and(|p| p.provenance.has_hidden_content())
    }
}
