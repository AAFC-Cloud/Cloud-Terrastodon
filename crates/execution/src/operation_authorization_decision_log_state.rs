use crate::OperationAuthorizationDecisionLogEntry;
use crate::OperationAuthorizationDecisionResponse;
use crate::OperationAuthorizationPermitDetails;
use std::collections::HashMap;
use std::collections::HashSet;
use std::sync::Weak;
use teamy_cancellation::CancellationScope;
use uuid::Uuid;

/// Indexed in-memory state materialized from an append-only
/// [`crate::OperationAuthorizationDecisionLog`].
#[derive(Debug, Default)]
pub(crate) struct OperationAuthorizationDecisionLogState {
    pub revision: u64,
    pub review_batch_transactions: HashSet<Uuid>,
    pub review_transactions: HashSet<Uuid>,
    pub disk_offset: u64,
    pub entries: Vec<OperationAuthorizationDecisionLogEntry>,
    pub decisions_by_operation: HashMap<String, Vec<OperationAuthorizationDecisionResponse>>,
    pub permits_by_id: HashMap<Uuid, OperationAuthorizationPermitDetails>,
    pub permit_uses: HashMap<Uuid, u64>,
    pub revoked_permits: HashSet<Uuid>,
    pub running: HashMap<Uuid, Vec<Weak<CancellationScope>>>,
}

impl OperationAuthorizationDecisionLogState {
    /// Fold one append-only log entry into the indexed state.
    pub(crate) fn apply_entry(&mut self, entry: OperationAuthorizationDecisionLogEntry) {
        match &entry {
            OperationAuthorizationDecisionLogEntry::ReviewSubmitted {
                transaction_id,
                responses,
                parent_uses,
            } => {
                if !self.review_batch_transactions.insert(*transaction_id) {
                    return;
                }
                for id in parent_uses {
                    *self.permit_uses.entry(*id).or_default() += 1;
                }
                let denied = responses
                    .iter()
                    .any(|r| matches!(r, OperationAuthorizationDecisionResponse::Deny(_)));
                for response in responses {
                    match response {
                        OperationAuthorizationDecisionResponse::Deny(deny) => self.apply_entry(
                            OperationAuthorizationDecisionLogEntry::CallDenied(deny.clone()),
                        ),
                        OperationAuthorizationDecisionResponse::Permit(_) if !denied => self
                            .apply_entry(OperationAuthorizationDecisionLogEntry::DecisionRecorded(
                                response.clone(),
                            )),
                        _ => {}
                    }
                }
                self.revision = self.revision.saturating_add(1);
                return;
            }
            OperationAuthorizationDecisionLogEntry::PermitsUsed {
                permit_ids,
                operation,
                used_at,
            } => {
                for &permit_id in permit_ids {
                    self.apply_entry(OperationAuthorizationDecisionLogEntry::PermitUsed {
                        permit_id,
                        operation: operation.clone(),
                        used_at: *used_at,
                    });
                }
                self.revision = self.revision.saturating_add(1);
                return;
            }
            OperationAuthorizationDecisionLogEntry::CallDenied(_) => {}
            OperationAuthorizationDecisionLogEntry::DecisionRecorded(response) => {
                if let OperationAuthorizationDecisionResponse::Permit(p) = response
                    && let Some(tx) = p.review_tx_id
                    && !self.review_transactions.insert(tx)
                {
                    return;
                }
                self.decisions_by_operation
                    .entry(response.operation().to_owned())
                    .or_default()
                    .push(response.clone());
                if let OperationAuthorizationDecisionResponse::Permit(permit) = response {
                    self.permits_by_id
                        .insert(permit.permit_id, (**permit).clone());
                }
            }
            OperationAuthorizationDecisionLogEntry::PermitUsed { permit_id, .. } => {
                let count = self.permit_uses.entry(*permit_id).or_insert(0);
                *count = count.saturating_add(1);
            }
            OperationAuthorizationDecisionLogEntry::PermitRevoked { permit_id, .. } => {
                self.revoked_permits.insert(*permit_id);
            }
        }
        self.revision = self.revision.saturating_add(1);
        self.entries.push(entry);
    }

    /// Return whether `permit_id` refers to a known permit whose scope persists to disk.
    pub(crate) fn is_permit_persistent(&self, permit_id: Uuid) -> bool {
        self.permits_by_id
            .get(&permit_id)
            .is_some_and(OperationAuthorizationPermitDetails::is_persistent)
    }
}
