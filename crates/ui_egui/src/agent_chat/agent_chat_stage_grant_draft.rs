use super::agent_chat_execution_timeout_choice::AgentChatExecutionTimeoutChoice;
use super::agent_chat_permit_argument_match_choice::AgentChatPermitArgumentMatchChoice;
use super::agent_chat_permit_draft::AgentChatPermitDraft;
use super::agent_chat_pipeline_permission::AgentChatPipelinePermission;
use cloud_terrastodon_execution::OperationAuthorizationScopeContext;
use cloud_terrastodon_shell::AgentApprovalRule;
use cloud_terrastodon_shell::AgentShellStage;
use cloud_terrastodon_shell::ShellRuleExpression;
use eyre::Result;
use facet::Facet;
use jiff::Timestamp;

/// Drafted authorization grant for one pending pipeline stage when permitting a command.
///
/// Each variant carries only the fields that apply to that grant mode so
/// contradictory combinations (such as a saved rule with a call budget or
/// expiration) cannot be represented.
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
#[facet(rename_all = "kebab-case", traits(Default))]
#[repr(u8)]
pub(super) enum AgentChatStageGrantDraft {
    /// Run this stage once for the current tool call.
    Once {
        /// Optional timeout for this single run.
        timeout: AgentChatExecutionTimeoutChoice,
    },
    /// Run this stage once, then pause after seeing results to decide on a reusable permit or rule.
    OnceDecideAfterResults {
        /// Optional timeout for this single run.
        timeout: AgentChatExecutionTimeoutChoice,
    },
    /// Record a reusable scoped permit in the decision log.
    ScopedPermit(AgentChatPermitDraft),
    /// Save a permanent shell authorization rule matching this command.
    PermanentRule {
        /// Whether the saved rule matches equivalent arguments or any arguments.
        arguments: AgentChatPermitArgumentMatchChoice,
    },
}

impl Default for AgentChatStageGrantDraft {
    fn default() -> Self {
        Self::Once {
            timeout: AgentChatExecutionTimeoutChoice::Default,
        }
    }
}

impl AgentChatStageGrantDraft {
    pub(super) const VARIANT_ONCE: usize = 0;
    pub(super) const VARIANT_ONCE_DEFER: usize = 1;
    pub(super) const VARIANT_SCOPED_PERMIT: usize = 2;
    pub(super) const VARIANT_PERMANENT_RULE: usize = 3;

    pub(super) const fn label_for_variant_index(index: usize) -> Option<&'static str> {
        match index {
            Self::VARIANT_ONCE => Some("Once"),
            Self::VARIANT_ONCE_DEFER => Some("Once, decide after results"),
            Self::VARIANT_SCOPED_PERMIT => Some("Scoped permit"),
            Self::VARIANT_PERMANENT_RULE => Some("Permanent rule"),
            _ => None,
        }
    }

    /// Ensure the active variant and its nested fields are valid for the stage's
    /// policy constraints and scope context.
    pub(super) fn normalize_for_context(
        &mut self,
        allow_customization: bool,
        offer_scoped_permits: bool,
        scope_context: &OperationAuthorizationScopeContext,
        has_canonical_arguments: bool,
    ) {
        if !allow_customization {
            *self = Self::default();
            return;
        }
        match self {
            Self::Once { .. } | Self::OnceDecideAfterResults { .. } => {}
            Self::ScopedPermit(permit) => {
                if !offer_scoped_permits {
                    *self = Self::default();
                } else {
                    permit.normalize_for_context(scope_context, has_canonical_arguments);
                }
            }
            Self::PermanentRule { arguments } => {
                if !has_canonical_arguments {
                    *arguments = AgentChatPermitArgumentMatchChoice::AnyArguments;
                }
            }
        }
    }

    /// Build the concrete permission (if any) and deferred-review flag for `stage`.
    pub(super) fn resolve_permission(
        &self,
        stage: &AgentShellStage,
        allow_customization: bool,
        scope_context: &OperationAuthorizationScopeContext,
        now: Timestamp,
    ) -> Result<(Option<AgentChatPipelinePermission>, bool)> {
        if !allow_customization {
            return Ok((None, false));
        }
        match self {
            Self::Once { timeout } => {
                let permission = if timeout.duration().is_some() {
                    let permit = AgentChatPermitDraft::build_once_permit(
                        *timeout,
                        stage,
                        scope_context,
                        now,
                    )?;
                    Some(AgentChatPipelinePermission::RecordPermit(Box::new(permit)))
                } else {
                    None
                };
                Ok((permission, false))
            }
            Self::OnceDecideAfterResults { timeout } => {
                let permission = if timeout.duration().is_some() {
                    let permit = AgentChatPermitDraft::build_once_permit(
                        *timeout,
                        stage,
                        scope_context,
                        now,
                    )?;
                    Some(AgentChatPipelinePermission::RecordPermit(Box::new(permit)))
                } else {
                    None
                };
                Ok((permission, true))
            }
            Self::ScopedPermit(draft) => {
                let permit = draft.build_permit(stage, scope_context, now)?;
                Ok((
                    Some(AgentChatPipelinePermission::RecordPermit(Box::new(permit))),
                    false,
                ))
            }
            Self::PermanentRule { arguments } => {
                let rule = match arguments {
                    AgentChatPermitArgumentMatchChoice::EquivalentArguments => {
                        stage.exact_permit_rule()?
                    }
                    AgentChatPermitArgumentMatchChoice::AnyArguments => {
                        ShellRuleExpression::for_operation_decision(
                            &stage.operation_name,
                            None,
                            AgentApprovalRule::Allow,
                        )?
                    }
                };
                Ok((Some(AgentChatPipelinePermission::SaveRule(rule)), false))
            }
        }
    }
}
