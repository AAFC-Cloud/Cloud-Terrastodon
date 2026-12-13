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

/// Drafted post-run grant choice for a stage approved with "Once, decide after results".
#[derive(Debug, Clone, Default, PartialEq, Eq, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub(super) enum AgentChatDeferredStageGrantDraft {
    /// Keep this command as a one-time run without granting future permission.
    #[default]
    KeepAsOnce,
    /// Record a reusable scoped permit in the decision log for future calls.
    ScopedPermit(AgentChatPermitDraft),
    /// Save a permanent shell authorization rule matching this command.
    PermanentRule {
        /// Whether the saved rule matches equivalent arguments or any arguments.
        arguments: AgentChatPermitArgumentMatchChoice,
    },
}

impl AgentChatDeferredStageGrantDraft {
    pub(super) const VARIANT_SCOPED_PERMIT: usize = 1;

    pub(super) fn normalize_for_context(
        &mut self,
        offer_scoped_permits: bool,
        scope_context: &OperationAuthorizationScopeContext,
        has_canonical_arguments: bool,
    ) {
        match self {
            Self::KeepAsOnce => {}
            Self::ScopedPermit(permit) => {
                if !offer_scoped_permits {
                    *self = Self::KeepAsOnce;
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

    pub(super) fn build_permission(
        &self,
        stage: &AgentShellStage,
        scope_context: &OperationAuthorizationScopeContext,
        now: Timestamp,
    ) -> Result<Option<AgentChatPipelinePermission>> {
        match self {
            Self::KeepAsOnce => Ok(None),
            Self::ScopedPermit(draft) => {
                let permit = draft.build_permit(stage, scope_context, now)?;
                Ok(Some(AgentChatPipelinePermission::RecordPermit(Box::new(
                    permit,
                ))))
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
                Ok(Some(AgentChatPipelinePermission::SaveRule(rule)))
            }
        }
    }
}
