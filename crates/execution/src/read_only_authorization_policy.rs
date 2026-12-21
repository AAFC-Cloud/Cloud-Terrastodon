use crate::ExecutionFuture;
use crate::OperationAuthorizationDecision;
use crate::OperationAuthorizationDecisionRequest;
use crate::OperationAuthorizationDenyDetails;
use crate::OperationAuthorizationPolicy;
use crate::OperationAuthorizationScope;
use cloud_terrastodon_registry::Effect;
use jiff::Timestamp;

/// Built-in authorization policy that denies any operation whose transitive
/// action subspace snapshot is missing or declares non-read effects.
///
/// Read-only operations abstain so downstream policies (such as interactive or
/// logged approval rules) can still decide admission.
#[derive(Debug, Clone, Copy, Default)]
pub struct ReadOnlyAuthorizationPolicy;

impl OperationAuthorizationPolicy for ReadOnlyAuthorizationPolicy {
    fn evaluate<'a>(
        &'a self,
        request: &'a OperationAuthorizationDecisionRequest,
    ) -> ExecutionFuture<'a, OperationAuthorizationDecision> {
        self.preview(request)
    }

    fn preview<'a>(
        &'a self,
        request: &'a OperationAuthorizationDecisionRequest,
    ) -> ExecutionFuture<'a, OperationAuthorizationDecision> {
        Box::pin(async move {
            let decision = match &request.subspace_snapshot {
                Some(snapshot) if snapshot.is_read_only() => {
                    OperationAuthorizationDecision::Abstain
                }
                Some(snapshot) => {
                    let non_read_effects = snapshot
                        .transitive_effects()
                        .into_iter()
                        .filter(|effect| *effect != Effect::Read)
                        .map(|effect| format!("{effect:?}"))
                        .collect::<Vec<_>>()
                        .join(", ");
                    OperationAuthorizationDecision::Deny(OperationAuthorizationDenyDetails {
                        decided_at: Timestamp::now(),
                        operation: request.operation.clone(),
                        reason: format!(
                            "Read-only policy denies `{}` (subspace `{}`) because it declares non-read effects: {non_read_effects}",
                            request.operation, snapshot.subspace
                        ),
                        scope: OperationAuthorizationScope::Global,
                        rule_id: Some("built-in:read-only-subshell".to_owned()),
                        rule_definition: None,
                    })
                }
                None => OperationAuthorizationDecision::Deny(OperationAuthorizationDenyDetails {
                    decided_at: Timestamp::now(),
                    operation: request.operation.clone(),
                    reason: format!(
                        "Read-only policy denies `{}` because no transitive action subspace snapshot was provided",
                        request.operation
                    ),
                    scope: OperationAuthorizationScope::Global,
                    rule_id: Some("built-in:read-only-subshell".to_owned()),
                    rule_definition: None,
                }),
            };
            eyre::Ok(decision)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::ReadOnlyAuthorizationPolicy;
    use crate::ExecutionOrigin;
    use crate::OperationAuthorizationDecision;
    use crate::OperationAuthorizationDecisionRequest;
    use crate::OperationAuthorizationPolicy;
    use crate::OperationAuthorizationScope;
    use crate::OperationAuthorizationScopeContext;
    use cloud_terrastodon_registry::Effect;
    use cloud_terrastodon_registry::TransitiveActionSubspaceSnapshot;
    use eyre::Result;

    fn sample_request(
        snapshot: Option<TransitiveActionSubspaceSnapshot>,
    ) -> OperationAuthorizationDecisionRequest {
        OperationAuthorizationDecisionRequest {
            caller: None,
            argument_provenance: Default::default(),
            pipeline_input: None,
            resources: Vec::new(),
            operation: "example::ModifyWidget".to_owned(),
            argument_shapes: Vec::new(),
            canonical_arguments: None,
            presented_arguments: None,
            subspace_snapshot: snapshot,
            origin: ExecutionOrigin::Agent,
            scope_context: OperationAuthorizationScopeContext::default(),
            parent_permit: None,
        }
    }

    #[tokio::test]
    async fn abstains_for_read_only_snapshots() -> Result<()> {
        let request = sample_request(Some(TransitiveActionSubspaceSnapshot {
            operation: "example::ModifyWidget".to_owned(),
            subspace: "inspect".to_owned(),
            direct_effects: vec![Effect::Read],
            children: vec![TransitiveActionSubspaceSnapshot {
                operation: "example::LookupChild".to_owned(),
                subspace: "default".to_owned(),
                direct_effects: vec![Effect::Read],
                children: Vec::new(),
            }],
        }));

        let decision = ReadOnlyAuthorizationPolicy.evaluate(&request).await?;
        assert_eq!(decision, OperationAuthorizationDecision::Abstain);
        Ok(())
    }

    #[tokio::test]
    async fn denies_non_read_and_missing_snapshots() -> Result<()> {
        let write_request = sample_request(Some(TransitiveActionSubspaceSnapshot {
            operation: "example::ModifyWidget".to_owned(),
            subspace: "apply".to_owned(),
            direct_effects: vec![Effect::Read],
            children: vec![TransitiveActionSubspaceSnapshot {
                operation: "example::WriteChild".to_owned(),
                subspace: "default".to_owned(),
                direct_effects: vec![Effect::Write, Effect::Solicit],
                children: Vec::new(),
            }],
        }));

        match ReadOnlyAuthorizationPolicy.evaluate(&write_request).await? {
            OperationAuthorizationDecision::Deny(deny) => {
                assert_eq!(deny.operation, "example::ModifyWidget");
                assert_eq!(deny.scope, OperationAuthorizationScope::Global);
                assert_eq!(deny.rule_id.as_deref(), Some("built-in:read-only-subshell"));
                assert!(deny.reason.contains("example::ModifyWidget"));
                assert!(deny.reason.contains("apply"));
                assert!(deny.reason.contains("Write"));
                assert!(deny.reason.contains("Solicit"));
            }
            other => panic!("expected Deny for write snapshot, got {other:?}"),
        }

        let missing_request = sample_request(None);
        match ReadOnlyAuthorizationPolicy
            .evaluate(&missing_request)
            .await?
        {
            OperationAuthorizationDecision::Deny(deny) => {
                assert_eq!(deny.operation, "example::ModifyWidget");
                assert_eq!(deny.rule_id.as_deref(), Some("built-in:read-only-subshell"));
                assert!(deny.reason.contains("example::ModifyWidget"));
                assert!(deny.reason.contains("snapshot"));
            }
            other => panic!("expected Deny for missing snapshot, got {other:?}"),
        }

        Ok(())
    }
}
