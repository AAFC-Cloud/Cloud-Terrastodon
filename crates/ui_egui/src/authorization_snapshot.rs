use crate::authorization_draft::AuthorizationDraft;
use crate::portal_tab_id::PortalTabId;
use cloud_terrastodon_execution::AuthorizationDecisionRequest;
use cloud_terrastodon_shell::CommandProfileId;
use cloud_terrastodon_shell::RuleCheckId;
use cloud_terrastodon_shell::RuleHistoryEntry;
use cloud_terrastodon_shell::RulePhase;
use std::sync::Arc;

/// A check and its last local draft. Never serialized or placed in a
/// navigation target. A resumed review can precede this window's history.
#[derive(Clone)]
pub(crate) struct AuthorizationSnapshot {
    pub id: RuleCheckId,
    pub tab: Option<PortalTabId>,
    pub profile: CommandProfileId,
    pub phase: RulePhase,
    pub recorded: Option<Arc<RuleHistoryEntry>>,
    pub request: Option<Arc<AuthorizationDecisionRequest>>,
    pub draft: Option<Arc<AuthorizationDraft>>,
    pub draft_revision: u64,
}

impl AuthorizationSnapshot {
    pub fn recorded(
        entry: &RuleHistoryEntry,
        tab: Option<PortalTabId>,
        request: Option<&AuthorizationDecisionRequest>,
    ) -> Self {
        Self {
            id: entry.check_id,
            tab,
            profile: entry.profile.clone(),
            phase: entry.phase,
            recorded: Some(Arc::new(entry.clone())),
            request: request
                .filter(|request| !request.has_hidden_inputs())
                .cloned()
                .map(Arc::new),
            draft: None,
            draft_revision: 0,
        }
    }

    /// The host supplies the run/call identity. An open page with the same
    /// command name is insufficient evidence of where the check originated.
    pub fn matches(
        &self,
        profile: &CommandProfileId,
        phase: RulePhase,
        request: &AuthorizationDecisionRequest,
    ) -> bool {
        let Some(actual) = &self.request else {
            return false;
        };
        let scope = request.scope_context();
        let prior = actual.scope_context();
        let same_run = scope.cell_run_id.is_some()
            && scope.notebook_id == prior.notebook_id
            && scope.cell_id == prior.cell_id
            && scope.cell_run_id == prior.cell_run_id;
        let same_call = scope.tool_call_id.is_some()
            && scope.thread_id == prior.thread_id
            && scope.tool_call_id == prior.tool_call_id;
        self.phase == phase
            && actual.is_result_disclosure() == request.is_result_disclosure()
            && (profile.follows_active() || &self.profile == profile)
            && (same_run || same_call || (self.recorded.is_none() && prior == scope))
            && scope.attempt_id == prior.attempt_id
            && actual.operation() == request.operation()
            && actual.origin() == request.origin()
            && actual.canonical_arguments() == request.canonical_arguments()
            && actual.presented_arguments() == request.presented_arguments()
    }
}
