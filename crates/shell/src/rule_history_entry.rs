use crate::AgentChatThreadId;
use crate::AgentShellCommand;
use crate::CallCommand;
use crate::CommandProfileId;
use crate::NotebookCellId;
use crate::NotebookId;
use crate::RuleCheckId;
use crate::RuleContribution;
use crate::RulePhase;
use crate::RuleVerdict;
use crate::agent_chat::ChatCallId;
use cloud_terrastodon_execution::AuthorizationDecisionRequest;
use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_execution::ExpressionSurface;
use cloud_terrastodon_registry::Effect;
use facet::Facet;
use jiff::Timestamp;
use std::collections::HashMap;
use std::sync::LazyLock;
use uuid::Uuid;

/// A live policy evaluation. This is an allowlist of metadata, never a
/// serialized request. The names remain readable even if a mod or a type
/// is absent in a later build. Resolve them against the current registry
/// only when inspecting the record.
#[derive(Debug, Clone, Eq, PartialEq, Facet)]
pub struct RuleHistoryEntry {
    /// Stable identity for links. Each evaluation has its own ID, even when
    /// several operations are reviewed in a single attempt.
    #[facet(default = RuleCheckId::legacy())]
    pub check_id: RuleCheckId,
    pub checked_at: Timestamp,
    pub profile: CommandProfileId,
    pub surface: ExpressionSurface,
    pub origin: ExecutionOrigin,
    pub phase: RulePhase,
    /// Policy outcome for this stage, before the user answers a prompt.
    pub decision: RuleVerdict,
    pub contributions: Vec<RuleContribution>,
    /// Absent in legacy checks or when no rule set actually ran.
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub audit: Option<crate::RuleAuditWitness>,
    pub command: String,
    pub operation: String,
    /// Qualified registry label only. Never capture the receiver or raw shell arguments.
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub method: Option<String>,
    pub argument_shapes: Vec<String>,
    pub effects: Option<Vec<Effect>>,
    pub attempt_id: Option<Uuid>,
    pub notebook: Option<NotebookId>,
    pub cell: Option<NotebookCellId>,
    pub run: Option<Uuid>,
    pub chat: Option<AgentChatThreadId>,
    pub call: Option<ChatCallId>,
}

impl RuleHistoryEntry {
    pub(crate) fn from_request(
        request: &AuthorizationDecisionRequest,
        profile: &CommandProfileId,
        decision: RuleVerdict,
        contributions: Vec<RuleContribution>,
    ) -> Option<Self> {
        let phase = if request.is_result_disclosure() {
            RulePhase::Disclosure
        } else {
            RulePhase::Admission
        };
        let operation_request = request.to_operation_request();
        let scope = &operation_request.scope_context;
        let surface = match scope.surface {
            Some(surface @ (ExpressionSurface::AgentChat | ExpressionSurface::NotebookCell)) => {
                surface
            }
            None if scope.notebook_id.is_some() => ExpressionSurface::NotebookCell,
            None if scope.thread_id.is_some() => ExpressionSurface::AgentChat,
            _ => return None,
        };
        static COMMANDS: LazyLock<HashMap<String, &'static str>> = LazyLock::new(|| {
            let commands = match AgentShellCommand::catalogue() {
                Ok(commands) => commands,
                Err(error) => {
                    tracing::warn!(error = %format!("{error:#}"), "Rule history will use operation names");
                    return HashMap::new();
                }
            };
            commands
                .iter()
                .map(|command| (command.canonical_operation_name(), command.name.as_str()))
                .collect()
        });
        Some(Self {
            check_id: RuleCheckId::new(),
            checked_at: Timestamp::now(),
            profile: profile.clone(),
            surface,
            origin: operation_request.origin,
            phase,
            decision,
            contributions,
            audit: None,
            command: COMMANDS
                .get(&operation_request.operation)
                .copied()
                .or_else(|| operation_request.operation.rsplit("::").next())
                .unwrap_or(&operation_request.operation)
                .to_owned(),
            operation: operation_request.operation.clone(),
            method: operation_request.subspace_snapshot.as_ref().and_then(
                |snapshot| match snapshot.children.as_slice() {
                    [method] if CallCommand::is_operation(&operation_request.operation) => {
                        Some(method.operation.clone())
                    }
                    _ => None,
                },
            ),
            argument_shapes: operation_request.argument_shapes,
            effects: operation_request
                .subspace_snapshot
                .as_ref()
                .map(|snapshot| snapshot.transitive_effects()),
            attempt_id: scope.attempt_id,
            notebook: scope
                .notebook_id
                .as_deref()
                .and_then(|value| value.parse().ok()),
            cell: scope
                .cell_id
                .as_deref()
                .and_then(|value| value.parse().ok()),
            run: scope
                .cell_run_id
                .as_deref()
                .and_then(|value| value.parse().ok()),
            chat: scope
                .thread_id
                .as_deref()
                .and_then(|value| value.parse().ok()),
            call: scope
                .tool_call_id
                .as_deref()
                .and_then(|value| value.parse().ok()),
        })
    }
}

cloud_terrastodon_registry::register_thing!(RuleHistoryEntry);
