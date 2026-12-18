use crate::AgentShellStage;
use cloud_terrastodon_execution::CanonicalOperationArguments;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::OperationAuthorizationDecisionRequest;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::TransitiveActionSubspaceSnapshot;
use cloud_terrastodon_registry::canonical_operation_name;
use eyre::Result;
use facet::Facet;
use facet_reflect::Peek;
use facet_value::peek_to_value;

/// A read to bind a later operation. Authorizing this operation conveys no
/// authority to invoke the consumer, whose concrete arguments are still unknown.
#[derive(Facet)]
pub(crate) struct StreamRead {
    pub consumer: String,
}

impl StreamRead {
    pub(crate) fn request(
        stage: &AgentShellStage,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<OperationAuthorizationDecisionRequest> {
        let operation = canonical_operation_name(Self::SHAPE);
        let args = Self {
            consumer: stage.operation_name.clone(),
        };
        let mut scope_context = executor.scope_context().clone();
        scope_context.attempt_id = Some(uuid::Uuid::new_v4());
        Ok(OperationAuthorizationDecisionRequest {
            caller: Some(executor.caller().clone()),
            origin: executor.origin(),
            scope_context,
            canonical_arguments: Some(CanonicalOperationArguments::new(peek_to_value(Peek::new(
                &args,
            ))?)),
            subspace_snapshot: Some(TransitiveActionSubspaceSnapshot {
                operation: operation.clone(),
                subspace: "default".into(),
                direct_effects: vec![Effect::Read],
                children: Vec::new(),
            }),
            operation,
            pipeline_input: stage.pipeline_input.clone(),
            resources: Vec::new(),
            argument_shapes: Vec::new(),
            argument_provenance: Default::default(),
            presented_arguments: None,
            parent_permit: None,
        })
    }
}
cloud_terrastodon_registry::register_thing!(StreamRead);
