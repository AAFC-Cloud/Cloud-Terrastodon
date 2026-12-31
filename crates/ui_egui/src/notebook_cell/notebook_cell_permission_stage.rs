use super::notebook_cell_permission_outcome::NotebookCellPermissionOutcome;
use crate::notebook_cell_permission_row::NotebookCellPermissionRow;
use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_execution::OperationAuthorizationDecision;
use cloud_terrastodon_execution::OperationAuthorizationDecisionRequest;
use cloud_terrastodon_execution::OperationAuthorizationPermitDetails;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_shell::AgentShellCommand;
use cloud_terrastodon_shell::AgentShellStage;
use cloud_terrastodon_shell::RuleContribution;
use tracing::warn;

/// One flattened pipeline stage's permission evaluation inside a Notebook cell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NotebookCellPermissionStage {
    pub command: String,
    pub operation: String,
    pub effects: Vec<Effect>,
    pub principal: ExecutionOrigin,
    pub outcome: NotebookCellPermissionOutcome,
    pub reason: String,
    pub runtime_calls: usize,
}

impl NotebookCellPermissionStage {
    pub(crate) fn command_label(operation: &str) -> String {
        match AgentShellCommand::catalogue() {
            Ok(commands) => commands
                .iter()
                .find(|command| command.canonical_operation_name() == operation)
                .map(|command| command.name.clone())
                .unwrap_or_else(|| operation.to_owned()),
            Err(error) => {
                warn!(
                    operation,
                    %error,
                    "Failed to resolve command label from shell catalogue"
                );
                operation.to_owned()
            }
        }
    }

    pub(crate) fn from_decision(
        command: String,
        request: &OperationAuthorizationDecisionRequest,
        decision: &OperationAuthorizationDecision,
        contributions: &[RuleContribution],
        automatic_read_only: bool,
        runtime: bool,
    ) -> Self {
        let effects = request
            .subspace_snapshot
            .as_ref()
            .map(|snapshot| snapshot.transitive_effects())
            .unwrap_or_default();
        let (outcome, reason) =
            Self::describe_decision(decision, contributions, &effects, automatic_read_only);
        Self {
            command,
            operation: request.operation.clone(),
            effects,
            principal: request.origin,
            outcome,
            reason,
            runtime_calls: usize::from(runtime),
        }
    }

    pub(crate) fn from_stage_pending(
        stage: &AgentShellStage,
        principal: ExecutionOrigin,
        reason: String,
    ) -> Self {
        let effects = if stage.awaits_method() {
            Vec::new()
        } else {
            stage.subspace_snapshot().transitive_effects()
        };
        Self {
            command: stage.command.clone(),
            operation: stage.operation_name.clone(),
            effects,
            principal,
            outcome: NotebookCellPermissionOutcome::Pending,
            reason,
            runtime_calls: 0,
        }
    }

    pub(crate) fn effects_label(&self) -> String {
        if self.effects.is_empty() {
            return "Pure".to_owned();
        }
        self.effects
            .iter()
            .map(|effect| match effect {
                Effect::Read => "Read",
                Effect::Write => "Write",
                Effect::Solicit => "Solicit",
            })
            .collect::<Vec<_>>()
            .join(", ")
    }

    pub(crate) fn to_table_row(&self, stage_number: usize) -> NotebookCellPermissionRow {
        let stage = if self.runtime_calls > 1 {
            format!("{} ×{}", self.command, self.runtime_calls)
        } else {
            self.command.clone()
        };
        NotebookCellPermissionRow {
            stage_number,
            stage,
            principal: self.principal.label(),
            effects: self.effects_label(),
            outcome: self.outcome.label(),
            operation: self.operation.clone(),
            reason: self.reason.clone(),
        }
    }

    fn describe_decision(
        decision: &OperationAuthorizationDecision,
        contributions: &[RuleContribution],
        effects: &[Effect],
        automatic_read_only: bool,
    ) -> (NotebookCellPermissionOutcome, String) {
        let mut reason = match decision {
            OperationAuthorizationDecision::Permit(permit) => {
                Self::describe_permit(permit, effects, automatic_read_only)
            }
            OperationAuthorizationDecision::Ask(ask) => {
                if ask.requires_confirmation {
                    match &ask.reason {
                        Some(reason) => format!("Fresh confirmation required · {reason}"),
                        None => "Fresh confirmation required".to_owned(),
                    }
                } else if let Some(stale) = &ask.stale_permit {
                    match &ask.reason {
                        Some(reason) => format!("{} ({reason})", stale.format_notice()),
                        None => stale.format_notice(),
                    }
                } else if let Some(reason) = &ask.reason {
                    format!("Approval required · {reason}")
                } else {
                    "Approval required (no matching rule or grant)".to_owned()
                }
            }
            OperationAuthorizationDecision::Deny(deny) => match &deny.rule_id {
                Some(rule_id) => format!("Denied by rule `{rule_id}` · {}", deny.reason),
                None => format!("Denied · {}", deny.reason),
            },
            OperationAuthorizationDecision::Abstain => "No matching rule".to_owned(),
        };
        if !contributions.is_empty() {
            let summary = contributions
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(", ");
            reason.push_str(&format!(" · Rules: {summary}"));
        }
        let outcome = match decision {
            OperationAuthorizationDecision::Permit(_) => NotebookCellPermissionOutcome::Permit,
            OperationAuthorizationDecision::Ask(_) => NotebookCellPermissionOutcome::Ask,
            OperationAuthorizationDecision::Deny(_) => NotebookCellPermissionOutcome::Deny,
            OperationAuthorizationDecision::Abstain => NotebookCellPermissionOutcome::Abstain,
        };
        (outcome, reason)
    }

    fn describe_permit(
        permit: &OperationAuthorizationPermitDetails,
        effects: &[Effect],
        automatic_read_only: bool,
    ) -> String {
        if let Some(rule_id) = &permit.rule_id {
            let mut text =
                if automatic_read_only && effects.iter().all(|effect| *effect == Effect::Read) {
                    format!("Auto-allowed read-only · matched profile rule `{rule_id}`")
                } else {
                    format!("Matched profile rule `{rule_id}`")
                };
            if let Some(note) = permit
                .note
                .as_deref()
                .filter(|note| !note.trim().is_empty())
            {
                text.push_str(&format!(" ({note})"));
            }
            return text;
        }
        if permit.granted_by.is_some() || permit.review_tx_id.is_some() {
            let mut parts = vec![format!("scope: {}", permit.scope)];
            if let Some(max_uses) = permit.max_uses {
                parts.push(format!("max uses: {max_uses}"));
            }
            if let Some(note) = permit
                .note
                .as_deref()
                .filter(|note| !note.trim().is_empty())
            {
                parts.push(note.to_owned());
            }
            return format!("Human approval granted ({})", parts.join(", "));
        }
        if automatic_read_only && effects.iter().all(|effect| *effect == Effect::Read) {
            "Auto-allowed (read-only)".to_owned()
        } else {
            format!("Permitted (scope: {})", permit.scope)
        }
    }
}
