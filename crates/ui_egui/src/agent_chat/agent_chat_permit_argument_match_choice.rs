use facet::Facet;

/// Whether a permit or saved shell rule requires structurally equivalent
/// arguments or matches any arguments for the operation.
#[derive(Debug, Clone, Default, PartialEq, Eq, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub(super) enum AgentChatPermitArgumentMatchChoice {
    /// Match only invocations whose canonical arguments are structurally equivalent to this command.
    #[default]
    EquivalentArguments,
    /// Match invocations of this operation with any arguments.
    AnyArguments,
    VaryFields {
        fields: Vec<String>,
    },
}

impl AgentChatPermitArgumentMatchChoice {
    pub(super) const fn from_variant_index(index: usize) -> Option<Self> {
        match index {
            0 => Some(Self::EquivalentArguments),
            1 => Some(Self::AnyArguments),
            2 => Some(Self::VaryFields { fields: Vec::new() }),
            _ => None,
        }
    }

    pub(super) fn rule(
        &self,
        stage: &cloud_terrastodon_shell::AgentShellStage,
    ) -> eyre::Result<cloud_terrastodon_shell::ShellRuleExpression> {
        use cloud_terrastodon_shell::{AgentApprovalRule, ShellRuleExpression};
        match self {
            Self::EquivalentArguments => stage.exact_permit_rule(),
            Self::AnyArguments => ShellRuleExpression::for_operation_decision(
                &stage.operation_name,
                None,
                AgentApprovalRule::Allow,
            ),
            Self::VaryFields { fields } => ShellRuleExpression::for_varying_arguments(
                &stage.operation_name,
                stage
                    .canonical_arguments
                    .as_ref()
                    .ok_or_else(|| eyre::eyre!("Canonical arguments unavailable"))?,
                fields,
            ),
        }
    }

    pub(super) fn label(&self) -> &'static str {
        match self {
            Self::EquivalentArguments => "Equivalent arguments",
            Self::VaryFields { .. } => "Vary selected arguments",
            Self::AnyArguments => "Any arguments",
        }
    }
}
