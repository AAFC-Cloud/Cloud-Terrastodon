use crate::CanonicalOperationArguments;
use crate::ExecutionOrigin;
use crate::OperationAuthorizationPermitDetails;
use crate::OperationAuthorizationScopeContext;
use crate::PresentedOperationArguments;
use crate::{
    CallerPrincipal, FieldProvenancePath, PipelineInputAuthorization, ResourceDescriptor,
    ValueProvenance,
};
use cloud_terrastodon_registry::TransitiveActionSubspaceSnapshot;
use facet::Facet;
use std::collections::BTreeMap;

/// Invocation metadata evaluated by an [`crate::OperationAuthorizationPolicy`]
/// before an operation executes.
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
pub struct OperationAuthorizationDecisionRequest {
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
}

cloud_terrastodon_registry::register_thing!(OperationAuthorizationDecisionRequest);

impl OperationAuthorizationDecisionRequest {
    pub fn effective_caller(&self) -> CallerPrincipal {
        if let Some(caller) = &self.caller {
            return caller.clone();
        }
        let context = &self.scope_context;
        match self.origin {
            ExecutionOrigin::User => match (&context.notebook_id, &context.cell_id) {
                (Some(n), Some(c)) => CallerPrincipal::NotebookCell {
                    notebook_id: n.clone(),
                    cell_id: c.clone(),
                    origin: self.origin,
                    chat_id: context.thread_id.clone(),
                },
                _ => CallerPrincipal::Human,
            },
            ExecutionOrigin::Agent => context
                .thread_id
                .clone()
                .map_or(CallerPrincipal::AnonymousAgent, |chat_id| {
                    CallerPrincipal::AgentChat { chat_id }
                }),
        }
    }
    pub fn has_hidden_inputs(&self) -> bool {
        self.argument_provenance
            .values()
            .any(ValueProvenance::has_hidden_content)
            || self
                .pipeline_input
                .as_ref()
                .is_some_and(|p| p.provenance.has_hidden_content())
    }
}
