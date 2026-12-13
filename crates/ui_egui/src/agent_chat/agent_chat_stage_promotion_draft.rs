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

/// Drafted post-run promotion turning a one-shot run into a reusable permit or saved rule.
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
#[facet(rename_all = "kebab-case", traits(Default))]
#[repr(u8)]
pub(super) enum AgentChatStagePromotionDraft {
    /// Record a reusable scoped permit in the decision log for future calls.
    ScopedPermit(AgentChatPermitDraft),
    /// Save a permanent shell authorization rule matching this command.
    PermanentRule {
        /// Whether the saved rule matches equivalent arguments or any arguments.
        arguments: AgentChatPermitArgumentMatchChoice,
    },
}

impl Default for AgentChatStagePromotionDraft {
    fn default() -> Self {
        Self::ScopedPermit(AgentChatPermitDraft::default())
    }
}

impl AgentChatStagePromotionDraft {
    pub(super) const VARIANT_SCOPED_PERMIT: usize = 0;

    pub(super) fn for_context(
        offer_scoped_permits: bool,
        scope_context: &OperationAuthorizationScopeContext,
        has_canonical_arguments: bool,
    ) -> Self {
        let mut draft = if offer_scoped_permits {
            Self::ScopedPermit(AgentChatPermitDraft::for_context(
                scope_context,
                has_canonical_arguments,
            ))
        } else {
            Self::PermanentRule {
                arguments: AgentChatPermitArgumentMatchChoice::EquivalentArguments,
            }
        };
        draft.normalize_for_context(offer_scoped_permits, scope_context, has_canonical_arguments);
        draft
    }

    pub(super) fn normalize_for_context(
        &mut self,
        offer_scoped_permits: bool,
        scope_context: &OperationAuthorizationScopeContext,
        has_canonical_arguments: bool,
    ) {
        match self {
            Self::ScopedPermit(permit) => {
                if !offer_scoped_permits {
                    *self = Self::PermanentRule {
                        arguments: if has_canonical_arguments {
                            AgentChatPermitArgumentMatchChoice::EquivalentArguments
                        } else {
                            AgentChatPermitArgumentMatchChoice::AnyArguments
                        },
                    };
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
    ) -> Result<AgentChatPipelinePermission> {
        match self {
            Self::ScopedPermit(draft) => {
                let permit = draft.build_permit(stage, scope_context, now)?;
                Ok(AgentChatPipelinePermission::RecordPermit(Box::new(permit)))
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
                Ok(AgentChatPipelinePermission::SaveRule(rule))
            }
        }
    }
}
