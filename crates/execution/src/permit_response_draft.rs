use crate::OperationAuthorizationArgumentMatch;
use crate::OperationAuthorizationDecisionRequest;
use crate::OperationAuthorizationPermitDetails;
use crate::OperationAuthorizationScope;
use crate::OptionalJiffSpanProxy;
use crate::OutputDisclosureChoice;
use crate::PipelineInputMatch;
use crate::ResourceCapabilityGrant;
use facet::Facet;
use jiff::Span;
use jiff::Timestamp;
use std::time::Duration;

/// Editable grant terms before the reviewed operation and snapshot are attached.
#[derive(Debug, Clone, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct PermitResponseDraft {
    pub scope: OperationAuthorizationScope,
    pub argument_match: OperationAuthorizationArgumentMatch,
    #[facet(default)]
    pub pipeline_match: Option<PipelineInputMatch>,
    #[facet(default)]
    pub resource_grants: Vec<ResourceCapabilityGrant>,
    #[facet(default, opaque, proxy = OptionalJiffSpanProxy)]
    pub grant_timespan: Option<Span>,
    #[facet(default)]
    pub execution_timeout: Option<Duration>,
    #[facet(default)]
    pub max_uses: Option<u64>,
    #[facet(default)]
    pub output_disclosure: OutputDisclosureChoice,
    #[facet(default)]
    pub note: Option<String>,
}

impl PartialEq for PermitResponseDraft {
    fn eq(&self, other: &Self) -> bool {
        self.scope == other.scope
            && self.argument_match == other.argument_match
            && self.pipeline_match == other.pipeline_match
            && self.resource_grants == other.resource_grants
            && self.grant_timespan.map(Span::fieldwise) == other.grant_timespan.map(Span::fieldwise)
            && self.execution_timeout == other.execution_timeout
            && self.max_uses == other.max_uses
            && self.output_disclosure == other.output_disclosure
            && self.note == other.note
    }
}

impl Eq for PermitResponseDraft {}

impl PermitResponseDraft {
    /// Stable grant identity across retries of one stage of a durable review.
    pub fn transaction_id(chat: &str, call: &str, revision: u64, stage: usize) -> uuid::Uuid {
        use sha2::Digest;
        use sha2::Sha256;
        let digest = Sha256::digest(format!("review/{chat}/{call}/{revision}/{stage}"));
        let mut bytes = [0; 16];
        bytes.copy_from_slice(&digest[..16]);
        uuid::Uuid::from_bytes(bytes)
    }
    pub fn validate(&self) -> Result<(), Vec<String>> {
        let mut errors = Vec::new();
        if self.max_uses == Some(0) {
            errors.push("Usage limit must be positive".into());
        }
        if self
            .grant_timespan
            .is_some_and(|s| s.is_negative() || s.is_zero())
        {
            errors.push("Grant timespan must be positive".into());
        }
        if self.execution_timeout == Some(Duration::ZERO) {
            errors.push("Execution timeout must be positive".into());
        }
        if self.argument_match.is_empty_selection() {
            errors.push("Select at least one argument field".into());
        }
        if matches!(
            self.scope,
            OperationAuthorizationScope::Attempt { .. }
                | OperationAuthorizationScope::ToolCall(_)
                | OperationAuthorizationScope::CellRun { .. }
        ) {
            if self.grant_timespan.is_some() {
                errors.push("Single invocation cannot have a grant timespan".into());
            }
            if self.max_uses != Some(1) {
                errors.push("Single invocation needs exactly one use".into());
            }
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }
    #[allow(
        clippy::wrong_self_convention,
        reason = "Review editors retain the draft after conversion"
    )]
    pub fn into_permit_details(
        &self,
        request: &OperationAuthorizationDecisionRequest,
        now: Timestamp,
    ) -> eyre::Result<OperationAuthorizationPermitDetails> {
        self.validate()
            .map_err(|errors| eyre::eyre!("{}", errors.join(", ")))?;
        if let OperationAuthorizationScope::Attempt { .. } = &self.scope {
            eyre::ensure!(
                self.scope == OperationAuthorizationScope::one_call(request)?,
                "Different review attempt"
            );
        }
        Ok(OperationAuthorizationPermitDetails {
            permit_id: OperationAuthorizationPermitDetails::new_permit_id(),
            operation: request.operation.clone(),
            granted_at: now,
            scope: self.scope.clone(),
            argument_match: self.argument_match.clone(),
            pipeline_match: self.pipeline_match.clone(),
            resource_grants: self.resource_grants.clone(),
            grant_timespan: self.grant_timespan,
            execution_timeout: self.execution_timeout,
            max_uses: self.max_uses,
            note: self.note.clone(),
            approved_subspace_snapshot: request
                .subspace_snapshot
                .clone()
                .ok_or_else(|| eyre::eyre!("Missing reviewed subspace snapshot"))?,
            rule_id: None,
            granted_by: None,
            review_tx_id: None,
            delegatable: false,
        })
    }
}

cloud_terrastodon_registry::register_thing!(PermitResponseDraft);
