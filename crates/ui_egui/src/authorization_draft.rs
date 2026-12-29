use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::AuthorizationDecisionRequest;
use cloud_terrastodon_execution::OperationAuthorizationArgumentMatch as Arguments;
use cloud_terrastodon_execution::ReviewResponseDraft;
use cloud_terrastodon_shell::AgentApprovalRule;
use cloud_terrastodon_shell::RulePhase;
use cloud_terrastodon_shell::ShellRuleExpression;
use cloud_terrastodon_shell::agent_chat::ChatReviewChoice;

/// The typed answer currently being edited. An execution grant and the
/// choice to share a completed tool result are independent responses.
#[derive(Clone, Eq, PartialEq)]
pub(crate) enum AuthorizationDraft {
    Execution(Box<ReviewResponseDraft>),
    Share,
    ShareDenialRule,
    WithRule {
        answer: Box<Self>,
        rule: ShellRuleExpression,
    },
    Withhold {
        reason: Option<String>,
        stop: bool,
    },
}

impl AuthorizationDraft {
    pub fn disclosure(share: bool, reason: &str, stop: bool) -> Self {
        if share {
            Self::Share
        } else {
            Self::Withhold {
                reason: (!reason.trim().is_empty()).then(|| reason.trim().to_owned()),
                stop,
            }
        }
    }

    pub fn with_rule(self, rule: Option<ShellRuleExpression>) -> Self {
        if let Some(rule) = rule {
            Self::WithRule {
                answer: Box::new(self),
                rule,
            }
        } else {
            self
        }
    }

    /// Render the operation and argument guard separately from the typed grant's lifetime.
    pub fn preview(&self, request: &AuthorizationDecisionRequest) -> Option<String> {
        if let Self::WithRule { rule, .. } = self {
            return Some(format!(
                "Rule saved on submit\n{}",
                rule.diagnostic_definition()
            ));
        }
        let Self::Execution(answer) = self else {
            return None;
        };
        let AuthorizationDecisionRequest::Execution(exec) = request else {
            return None;
        };
        if request.has_hidden_inputs() {
            return None;
        }
        let expression = match answer.as_ref() {
            ReviewResponseDraft::Permit(permit) => match &permit.argument_match {
                Arguments::AnyArguments => ShellRuleExpression::for_operation_decision(
                    &exec.operation,
                    None,
                    AgentApprovalRule::Allow,
                ),
                Arguments::StructurallyEquivalent(args) => {
                    ShellRuleExpression::for_operation_decision(
                        &exec.operation,
                        Some(args),
                        AgentApprovalRule::Allow,
                    )
                }
                Arguments::Fields(fields) => {
                    let names: Vec<_> =
                        fields.keys().map(|path| path.as_str().to_owned()).collect();
                    ShellRuleExpression::for_agent_fields(
                        exec,
                        &names,
                        AgentApprovalRule::Allow,
                        false,
                    )
                }
                _ => return None,
            },
            ReviewResponseDraft::Deny(_) => {
                return Some("Deny this invocation only. No rule will be saved.".into());
            }
        }
        .ok()?;
        Some(format!(
            "Operation and argument match only · grant limits are shown below\n{}",
            expression.diagnostic_definition()
        ))
    }

    pub fn phase(&self) -> RulePhase {
        match self {
            Self::Execution(_) => RulePhase::Admission,
            Self::WithRule { answer, .. } => answer.phase(),
            Self::Share | Self::ShareDenialRule | Self::Withhold { .. } => RulePhase::Disclosure,
        }
    }

    pub fn disclosure_choice(&self) -> Option<ChatReviewChoice> {
        match self {
            Self::WithRule { answer, .. } => answer.disclosure_choice(),
            Self::ShareDenialRule => Some(ChatReviewChoice::ShareDenialRule),
            Self::Execution(_) => None,
            Self::Share => Some(ChatReviewChoice::Share),
            Self::Withhold { reason, stop } => Some(ChatReviewChoice::Deny {
                reason: reason.clone(),
                stop: *stop,
            }),
        }
    }

    pub fn output(&self) -> CliOutput {
        match self {
            Self::WithRule { answer, .. } => answer.output(),
            Self::ShareDenialRule => CliOutput::facet(ChatReviewChoice::ShareDenialRule),
            Self::Execution(draft) => CliOutput::facet(draft.as_ref().clone()),
            Self::Share => CliOutput::facet(ChatReviewChoice::Share),
            Self::Withhold { reason, stop } => CliOutput::facet(ChatReviewChoice::Deny {
                reason: reason.clone(),
                stop: *stop,
            }),
        }
    }
}
