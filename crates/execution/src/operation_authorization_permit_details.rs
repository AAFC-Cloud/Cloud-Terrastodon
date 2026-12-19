use crate::CallerPrincipal;
use crate::OperationAuthorizationArgumentMatch;
use crate::OperationAuthorizationDecisionRequest;
use crate::OperationAuthorizationScope;
use crate::OptionalJiffSpanProxy;
use crate::PipelineInputMatch;
use crate::ResourceCapabilityGrant;
use cloud_terrastodon_registry::TransitiveActionSubspaceSnapshot;
use eyre::Context;
use eyre::Result;
use facet::Facet;
use jiff::Span;
use jiff::Timestamp;
use jiff::tz::TimeZone;
use std::time::Duration;
use uuid::Uuid;

/// Recorded authorization permit binding an operation, argument matcher,
/// scope, optional expiry and usage cap, and its approved transitive action
/// subspace snapshot.
#[derive(Debug, Clone, Facet)]
pub struct OperationAuthorizationPermitDetails {
    #[facet(default)]
    pub pipeline_match: Option<PipelineInputMatch>,
    #[facet(default)]
    pub resource_grants: Vec<ResourceCapabilityGrant>,
    #[facet(default)]
    pub granted_by: Option<CallerPrincipal>,
    #[facet(default)]
    pub review_tx_id: Option<Uuid>,
    /// Explicit authority to delegate this operation, including operations without resources.
    #[facet(default)]
    pub delegatable: bool,
    pub permit_id: Uuid,
    pub operation: String,
    pub granted_at: Timestamp,
    #[facet(default, opaque, proxy = OptionalJiffSpanProxy)]
    pub grant_timespan: Option<Span>,
    #[facet(default)]
    pub execution_timeout: Option<Duration>,
    #[facet(default)]
    pub max_uses: Option<u64>,
    pub scope: OperationAuthorizationScope,
    pub argument_match: OperationAuthorizationArgumentMatch,
    pub approved_subspace_snapshot: TransitiveActionSubspaceSnapshot,
    #[facet(default)]
    pub rule_id: Option<String>,
    #[facet(default)]
    pub note: Option<String>,
}

impl PartialEq for OperationAuthorizationPermitDetails {
    fn eq(&self, other: &Self) -> bool {
        self.pipeline_match == other.pipeline_match
            && self.resource_grants == other.resource_grants
            && self.granted_by == other.granted_by
            && self.review_tx_id == other.review_tx_id
            && self.delegatable == other.delegatable
            && self.permit_id == other.permit_id
            && self.operation == other.operation
            && self.granted_at == other.granted_at
            && self.grant_timespan.map(Span::fieldwise) == other.grant_timespan.map(Span::fieldwise)
            && self.execution_timeout == other.execution_timeout
            && self.max_uses == other.max_uses
            && self.scope == other.scope
            && self.argument_match == other.argument_match
            && self.approved_subspace_snapshot == other.approved_subspace_snapshot
            && self.rule_id == other.rule_id
            && self.note == other.note
    }
}

impl Eq for OperationAuthorizationPermitDetails {}

impl OperationAuthorizationPermitDetails {
    /// A durable chat may resume a reviewed call after restart. Its use and
    /// revocation records must survive with it. Ordinary one-shot grants stay transient.
    pub(crate) fn is_persistent(&self) -> bool {
        self.scope.is_persistent()
            || (self.review_tx_id.is_some()
                && matches!(
                    self.scope,
                    OperationAuthorizationScope::ToolCall(_)
                        | OperationAuthorizationScope::Attempt { .. }
                ))
    }
    /// Allocate a fresh unique permit identifier.
    #[must_use]
    pub fn new_permit_id() -> Uuid {
        Uuid::new_v4()
    }

    /// Compute the UTC expiration instant when [`Self::grant_timespan`] is set.
    ///
    /// Calendar spans (such as `P7D`) and time spans (such as `PT8H`) are
    /// resolved relative to [`Self::granted_at`] in UTC.
    pub fn expires_at(&self) -> Result<Option<Timestamp>> {
        self.grant_timespan
            .map(|span| {
                let expiry = self
                    .granted_at
                    .to_zoned_datetime(TimeZone::UTC)
                    .checked_add(span)
                    .wrap_err("computing permit expiration timestamp")?;
                eyre::Ok(expiry.timestamp())
            })
            .transpose()
    }

    /// Return whether this permit has expired at `now`.
    pub fn is_expired_at(&self, now: Timestamp) -> Result<bool> {
        Ok(self.expires_at()?.is_some_and(|expiry| now >= expiry))
    }

    /// Verify that `actual` is still covered by [`Self::approved_subspace_snapshot`].
    pub fn covers_snapshot(&self, actual: &TransitiveActionSubspaceSnapshot) -> Result<(), String> {
        self.approved_subspace_snapshot.covers(actual)
    }

    /// Return whether this permit matches the request's operation name, principal,
    /// ambient scope context, and canonicalized arguments.
    pub fn matches_identity(&self, request: &OperationAuthorizationDecisionRequest) -> bool {
        let caller = request.effective_caller();
        self.operation == request.operation
            && !(caller.chat_id().is_some()
                && self.scope.principal() == Some(crate::ExecutionOrigin::User)
                && !matches!(self.scope, OperationAuthorizationScope::Attempt { .. }))
            && !matches!(&self.scope, OperationAuthorizationScope::Attempt { caller, .. }
                if caller != &request.effective_caller() || self.max_uses != Some(1))
            && self
                .scope
                .matches_for_caller(&caller, &request.scope_context)
            && self.argument_match.matches(request)
            && self
                .pipeline_match
                .as_ref()
                .is_none_or(|m| m.matches(request.pipeline_input.as_ref()))
    }
}

cloud_terrastodon_registry::register_thing!(OperationAuthorizationPermitDetails);
