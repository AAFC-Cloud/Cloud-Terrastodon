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
use crate::ResourceCapabilityRight;
use crate::ResourceDescriptor;
use crate::ResourceKind;
use crate::ValueProvenance;
use cloud_terrastodon_registry::FunctionKind;
use cloud_terrastodon_registry::FunctionTraitContract;
use cloud_terrastodon_registry::TransitiveActionSubspaceSnapshot;
use facet::Facet;
use facet_value::Value;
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

cloud_terrastodon_registry::register_fn_ref!(
    OperationAuthorizationDecisionRequest => bool,
    kind = FunctionKind::Projection,
    label = "read_only",
    trait_contract = FunctionTraitContract::Inherent,
    infallible = OperationAuthorizationDecisionRequest::read_only,
);

cloud_terrastodon_registry::register_fn_ref!(
    OperationAuthorizationDecisionRequest => Vec<String>,
    kind = FunctionKind::Projection,
    label = "account_selectors",
    trait_contract = FunctionTraitContract::Inherent,
    infallible = OperationAuthorizationDecisionRequest::account_selectors,
);

cloud_terrastodon_registry::register_fn_ref!(
    OperationAuthorizationDecisionRequest => Vec<String>,
    kind = FunctionKind::Projection,
    label = "tenant_selectors",
    trait_contract = FunctionTraitContract::Inherent,
    infallible = OperationAuthorizationDecisionRequest::tenant_selectors,
);

cloud_terrastodon_registry::register_fn_ref!(
    OperationAuthorizationDecisionRequest => CallerPrincipal,
    kind = FunctionKind::Projection,
    label = "effective_caller",
    trait_contract = FunctionTraitContract::Inherent,
    infallible = OperationAuthorizationDecisionRequest::effective_caller,
);

impl OperationAuthorizationDecisionRequest {
    /// A request with an unknown effect tree cannot be approved as read-only.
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

    // A simulation has only the literal selector. During live review include
    // equivalent names supplied by canonicalization for this exact field.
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

    /// An approved open grants exactly the reviewed target and mode, and a
    /// create-new rule also grants follow-up access on a create-new-leased
    /// handle, even when the command argument constraint is broader. Never
    /// delegate a lease.
    pub fn reviewed_file_grants(&self) -> Vec<ResourceCapabilityGrant> {
        self.referenced_resources()
            .filter(|r| {
                r.kind == ResourceKind::LiveFileHandle
                    && !r.revoked
                    && !r.required_rights.is_empty()
                    && (r.live_handle_id.is_none()
                        || r.rights.contains(&ResourceCapabilityRight::CreateNew))
            })
            .map(|r| ResourceCapabilityGrant {
                kind: r.kind,
                id: Some(r.id.clone()),
                allowed_rights: r.required_rights.clone(),
                live_handle_id: r.live_handle_id,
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::LiveHandleId;

    fn base_request() -> OperationAuthorizationDecisionRequest {
        OperationAuthorizationDecisionRequest {
            caller: Some(CallerPrincipal::AnonymousAgent),
            argument_provenance: Default::default(),
            pipeline_input: None,
            resources: Vec::new(),
            operation: "example::Write".to_owned(),
            argument_shapes: Vec::new(),
            canonical_arguments: None,
            presented_arguments: None,
            subspace_snapshot: None,
            origin: ExecutionOrigin::Agent,
            scope_context: Default::default(),
            parent_permit: None,
        }
    }

    #[test]
    fn reviewed_file_grants_cover_stage_one_and_create_new_leased_pipeline_handles() {
        let handle_id = LiveHandleId::new();
        let create_new_lease = ResourceDescriptor {
            kind: ResourceKind::LiveFileHandle,
            id: "/tmp/cttranscript-a.txt".to_owned(),
            owner: CallerPrincipal::AnonymousAgent,
            live_handle_id: Some(handle_id),
            generation: 1,
            rights: vec![
                ResourceCapabilityRight::Read,
                ResourceCapabilityRight::Write,
                ResourceCapabilityRight::CreateNew,
                ResourceCapabilityRight::Seek,
            ],
            required_rights: vec![ResourceCapabilityRight::Write],
            revoked: false,
            label: None,
        };
        let mut stage_two = base_request();
        stage_two.pipeline_input = Some(PipelineInputAuthorization {
            shape: "ResourceDescriptor".to_owned(),
            canonical_value: None,
            value_digest: None,
            bound_field: None,
            resource: Some(create_new_lease),
            provenance: ValueProvenance::new(),
        });
        let grants = stage_two.reviewed_file_grants();
        assert_eq!(grants.len(), 1);
        assert_eq!(grants[0].live_handle_id, Some(handle_id));
        assert_eq!(
            grants[0].allowed_rights,
            vec![ResourceCapabilityRight::Write]
        );
        assert!(stage_two.resource_ask(&grants).is_none());

        // Non-create-new live handles must NOT receive automatic grants via reviewed_file_grants.
        let regular_write_lease = ResourceDescriptor {
            kind: ResourceKind::LiveFileHandle,
            id: "/tmp/existing.txt".to_owned(),
            owner: CallerPrincipal::AnonymousAgent,
            live_handle_id: Some(LiveHandleId::new()),
            generation: 1,
            rights: vec![
                ResourceCapabilityRight::Read,
                ResourceCapabilityRight::Write,
                ResourceCapabilityRight::Seek,
            ],
            required_rights: vec![ResourceCapabilityRight::Write],
            revoked: false,
            label: None,
        };
        let mut regular = base_request();
        regular.pipeline_input = Some(PipelineInputAuthorization {
            shape: "ResourceDescriptor".to_owned(),
            canonical_value: None,
            value_digest: None,
            bound_field: None,
            resource: Some(regular_write_lease),
            provenance: ValueProvenance::new(),
        });
        assert!(regular.reviewed_file_grants().is_empty());
    }
}
