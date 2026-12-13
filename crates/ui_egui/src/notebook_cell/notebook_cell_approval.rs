use super::notebook_cell_approval_scope::NotebookCellApprovalScope;
use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_execution::OperationAuthorizationArgumentMatch;
use cloud_terrastodon_execution::OperationAuthorizationDecisionLog;
use cloud_terrastodon_execution::OperationAuthorizationDecisionResponse;
use cloud_terrastodon_execution::OperationAuthorizationPermitDetails;
use cloud_terrastodon_shell::AgentShellStage;
use eyre::Result;
use jiff::Timestamp;

/// Pending inline write-authorization prompt for a manual Notebook cell run.
///
/// Grants stay actor-separated by default (`ExecutionOrigin::User`); the user
/// must explicitly opt in to also grant [`ExecutionOrigin::Agent`].
pub(crate) struct NotebookCellApproval {
    pub stages: Vec<AgentShellStage>,
    pub scope: NotebookCellApprovalScope,
    pub also_grant_agent: bool,
    pub advance_after_approval: bool,
    pub reason: Option<String>,
}

impl NotebookCellApproval {
    pub fn new(
        stages: Vec<AgentShellStage>,
        advance_after_approval: bool,
        reason: Option<String>,
    ) -> Self {
        Self {
            stages,
            scope: NotebookCellApprovalScope::Once,
            also_grant_agent: false,
            advance_after_approval,
            reason,
        }
    }

    /// Record the selected permit(s) into `decision_log` for `ExecutionOrigin::User`
    /// and, only when explicitly opted in, for `ExecutionOrigin::Agent`.
    pub fn record_grants(
        &self,
        decision_log: &OperationAuthorizationDecisionLog,
        notebook_id: &str,
        cell_id: &str,
    ) -> Result<()> {
        let now = Timestamp::now();
        let origins: &[ExecutionOrigin] = if self.also_grant_agent {
            &[ExecutionOrigin::User, ExecutionOrigin::Agent]
        } else {
            &[ExecutionOrigin::User]
        };
        for stage in &self.stages {
            let snapshot = stage.subspace_snapshot();
            let max_uses = matches!(self.scope, NotebookCellApprovalScope::Once).then_some(1);
            for &origin in origins {
                let permit = OperationAuthorizationPermitDetails {
                    permit_id: OperationAuthorizationPermitDetails::new_permit_id(),
                    operation: stage.operation_name.clone(),
                    granted_at: now,
                    grant_timespan: None,
                    execution_timeout: None,
                    max_uses,
                    scope: self.scope.resolve(origin, notebook_id, cell_id),
                    argument_match: if stage.requires_mod_admission() {
                        OperationAuthorizationArgumentMatch::StructurallyEquivalent(
                            stage.canonical_arguments.clone().ok_or_else(|| eyre::eyre!("mod approval requires canonical arguments"))?
                        )
                    } else {
                        OperationAuthorizationArgumentMatch::AnyArguments
                    },
                    approved_subspace_snapshot: snapshot.clone(),
                    rule_id: None,
                    note: Some(format!(
                        "Approved in notebook for {} ({})",
                        origin.label(),
                        stage.command
                    )),
                };
                decision_log.record_decision(OperationAuthorizationDecisionResponse::permit(
                    permit,
                ))?;
            }
        }
        Ok(())
    }
}
