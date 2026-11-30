use super::agent_approval_rule::AgentApprovalRule;
use cloud_terrastodon_shell::AgentShellCommand;
use facet::Shape;
use std::collections::HashMap;

/// Window-local approval policy. Active turns take a snapshot when submitted.
#[derive(Clone, Default)]
pub(super) struct AgentApprovalPolicy {
    pub shell_tool: AgentApprovalRule,
    commands: HashMap<&'static Shape, AgentApprovalRule>,
}

impl AgentApprovalPolicy {
    pub(super) fn command_mut(
        &mut self,
        command: &AgentShellCommand,
    ) -> Option<&mut AgentApprovalRule> {
        command
            .registration
            .configurable
            .then(|| self.commands.entry(command.registration.shape).or_default())
    }

    pub(super) fn pipeline(&self, commands: &[&AgentShellCommand]) -> AgentApprovalRule {
        let mut rule = AgentApprovalRule::Allow;
        for command in commands {
            // Fixed-confirmation commands always ask, even if a stale preference exists.
            let command_rule = if command.registration.configurable {
                self.commands
                    .get(command.registration.shape)
                    .copied()
                    .unwrap_or_default()
            } else {
                AgentApprovalRule::Ask
            };
            match command_rule {
                AgentApprovalRule::Deny => return AgentApprovalRule::Deny,
                AgentApprovalRule::Ask => rule = AgentApprovalRule::Ask,
                AgentApprovalRule::Allow => {}
            }
        }
        rule
    }
}
