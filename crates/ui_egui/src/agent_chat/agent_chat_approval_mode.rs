use cloud_terrastodon_shell::AgentChatSettings;

/// A thread's additional approval restrictions for its next turn.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(super) enum AgentChatApprovalMode {
    #[default]
    Default,
    AlwaysAsk,
    ReadOnly,
}

impl AgentChatApprovalMode {
    pub const ALL: [Self; 3] = [Self::Default, Self::AlwaysAsk, Self::ReadOnly];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Default => "Default",
            Self::AlwaysAsk => "Always ask",
            Self::ReadOnly => "Read-only",
        }
    }

    pub const fn description(self) -> &'static str {
        match self {
            Self::Default => "Use the saved approval rules.",
            Self::AlwaysAsk => {
                "Ask before actions the saved rules allow. Denied actions stay blocked."
            }
            Self::ReadOnly => "Use the saved rules for reads and transformations. Deny writes.",
        }
    }

    pub const fn apply(self, mut settings: AgentChatSettings) -> AgentChatSettings {
        match self {
            Self::Default => {}
            Self::AlwaysAsk => settings.force_approval = true,
            Self::ReadOnly => settings.read_only = true,
        }
        settings
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_shell::AgentApprovalPolicy;
    use cloud_terrastodon_shell::AgentApprovalRule;
    use cloud_terrastodon_shell::AgentApprovalTarget;

    #[test]
    fn thread_modes_preserve_saved_restrictions() {
        let mut policy = AgentApprovalPolicy::default();
        let defaults = policy.settings;
        policy.settings = AgentChatApprovalMode::ReadOnly.apply(defaults);
        assert!(policy.settings.read_only);
        assert_eq!(
            policy.rule(&AgentApprovalTarget::ToolResult),
            AgentApprovalRule::Allow
        );

        policy.settings = AgentChatApprovalMode::AlwaysAsk.apply(policy.settings);
        assert!(policy.settings.read_only);
        assert_eq!(
            policy.rule(&AgentApprovalTarget::ToolResult),
            AgentApprovalRule::Ask
        );
        assert_eq!(AgentChatApprovalMode::Default.apply(defaults), defaults);
    }
}
