use crate::CallerPrincipal;
use crate::CanonicalOperationArguments;
use crate::ExecutionOrigin;
use crate::FieldProvenancePath;
use crate::OperationAuthorizationAskDetails;
use crate::OperationAuthorizationDecision;
use crate::OperationAuthorizationDenyDetails;
use crate::OperationAuthorizationPermitDetails;
use crate::OperationAuthorizationScope;
use crate::OperationAuthorizationScopeContext;
use crate::PipelineInputAuthorization;
use crate::PresentedOperationArguments;
use crate::ResourceCapabilityGrant;
use crate::ResourceDescriptor;
use crate::ResourceKind;
use crate::ValueProvenance;
use cloud_terrastodon_registry::TransitiveActionSubspaceSnapshot;
use facet::Facet;
use jiff::Timestamp;
use std::collections::BTreeMap;

/// Invocation metadata evaluated by an [`crate::OperationAuthorizationPolicy`]
/// before an operation executes.
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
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
    /// An approved open grants exactly the reviewed target and mode, even
    /// when the command argument constraint is broader. Never delegate a lease.
    pub fn reviewed_file_grants(&self) -> Vec<ResourceCapabilityGrant> {
        self.resources
            .iter()
            .filter(|r| {
                r.kind == ResourceKind::LiveFileHandle && r.live_handle_id.is_none() && !r.revoked
            })
            .map(|r| ResourceCapabilityGrant {
                kind: r.kind,
                id: Some(r.id.clone()),
                allowed_rights: r.required_rights.clone(),
                live_handle_id: None,
                generation: Some(r.generation),
                delegatable: false,
            })
            .collect()
    }
    pub fn effective_caller(&self) -> CallerPrincipal {
        if let Some(caller) = &self.caller {
            return caller.clone();
        }
        CallerPrincipal::from_scope(self.origin, &self.scope_context)
    }
    pub fn referenced_resources(&self) -> impl Iterator<Item = &ResourceDescriptor> {
        let mut references: Vec<_> = self
            .resources
            .iter()
            .chain(
                self.pipeline_input
                    .iter()
                    .filter_map(|input| input.resource.as_ref()),
            )
            .collect();
        let values = self
            .argument_provenance
            .values()
            .chain(self.pipeline_input.iter().map(|input| &input.provenance))
            .flat_map(ValueProvenance::lineage);
        for lineage in values {
            for resource in &lineage.resources {
                let subsumed = references.iter().any(|existing| {
                    existing.kind == resource.kind
                        && existing.id == resource.id
                        && existing.owner == resource.owner
                        && existing.live_handle_id == resource.live_handle_id
                        && existing.generation == resource.generation
                        && existing.revoked == resource.revoked
                        && resource
                            .required_rights
                            .iter()
                            .all(|right| existing.required_rights.contains(right))
                });
                if !subsumed {
                    references.push(resource);
                }
            }
        }
        references.into_iter()
    }
    pub fn deny(&self, now: Timestamp, reason: String) -> OperationAuthorizationDecision {
        OperationAuthorizationDecision::Deny(OperationAuthorizationDenyDetails {
            decided_at: now,
            operation: self.operation.clone(),
            reason,
            scope: OperationAuthorizationScope::GlobalForOrigin(self.origin),
            rule_id: None,
            rule_definition: None,
        })
    }
    pub fn revoked_denial(&self, now: Timestamp) -> Option<OperationAuthorizationDecision> {
        self.referenced_resources()
            .find(|r| r.revoked)
            .map(|r| self.deny(now, format!("Revoked resource {:?} {}", r.kind, r.id)))
    }
    pub fn unowned_resources(&self) -> impl Iterator<Item = &ResourceDescriptor> {
        let caller = self.effective_caller();
        self.referenced_resources()
            .filter(move |r| caller == CallerPrincipal::AnonymousAgent || r.owner != caller)
    }
    pub fn resource_ask(
        &self,
        grants: &[ResourceCapabilityGrant],
    ) -> Option<OperationAuthorizationDecision> {
        self.unowned_resources()
            .find(|r| !grants.iter().any(|g| g.covers(r)))
            .map(|r| {
                OperationAuthorizationDecision::Ask(OperationAuthorizationAskDetails {
                    reason: Some(format!("Missing authorization for {:?} {}", r.kind, r.id)),
                    ..Default::default()
                })
            })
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
