use crate::AgentApprovalEntry;
use crate::AgentApprovalRule;
use crate::AgentApprovalTarget;
use crate::AgentChatSettings;
use crate::AgentShellCommand;
use eyre::Result;
use eyre::eyre;
use facet::Facet;
use std::collections::BTreeMap;

/// Approval overrides shared by the CLI and GUI. Active turns take a snapshot.
#[derive(Debug, Clone, Default, Eq, PartialEq, Facet)]
pub struct AgentApprovalPolicy {
    #[facet(default)]
    rules: BTreeMap<String, AgentApprovalRule>,
    #[facet(default)]
    pub settings: AgentChatSettings,
}

impl AgentApprovalPolicy {
    /// The rule applied to this gate during the turn.
    pub fn rule(&self, target: &AgentApprovalTarget) -> AgentApprovalRule {
        self.settings.effective_rule(self.configured_rule(target))
    }

    /// The saved rule or its built-in default.
    pub fn configured_rule(&self, target: &AgentApprovalTarget) -> AgentApprovalRule {
        self.rules
            .get(target.name())
            .copied()
            .unwrap_or_else(|| target.default_rule())
    }

    pub fn set(&mut self, target: &AgentApprovalTarget, rule: AgentApprovalRule) {
        self.rules.insert(target.name().to_owned(), rule);
    }

    pub fn pipeline(&self, commands: &[&AgentShellCommand]) -> AgentApprovalRule {
        let mut rule = AgentApprovalRule::Allow;
        for command in commands {
            let command_rule = self
                .rules
                .get(command.name.as_str())
                .copied()
                .unwrap_or_else(|| AgentApprovalTarget::command_default(command));
            match command_rule {
                AgentApprovalRule::Deny => return AgentApprovalRule::Deny,
                AgentApprovalRule::Ask => rule = AgentApprovalRule::Ask,
                AgentApprovalRule::Allow => {}
            }
        }
        self.settings.effective_rule(rule)
    }

    /// Compute every current decision, including rules with no saved override.
    pub fn entries(&self) -> Result<Vec<AgentApprovalEntry>> {
        let commands = AgentShellCommand::catalogue()
            .map_err(|error| eyre!("reflecting the agent shell commands: {error:#}"))?;
        Ok([
            AgentApprovalTarget::ShellTool,
            AgentApprovalTarget::ToolResult,
        ]
        .into_iter()
        .chain(
            commands
                .iter()
                .map(|command| AgentApprovalTarget::Command(command.name.clone())),
        )
        .map(|target| AgentApprovalEntry {
            rule: self.rule(&target),
            target,
        })
        .collect())
    }
}
