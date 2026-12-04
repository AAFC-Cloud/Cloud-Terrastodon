use crate::AgentApprovalRule;
use crate::AgentShellCommand;
use eyre::Report;
use facet::Facet;
use std::fmt;
use std::str::FromStr;

/// Identifies an approval gate by its stable name in the app-home policy.
#[derive(Debug, Clone, Eq, PartialEq, Facet)]
#[facet(proxy = String)]
#[repr(u8)]
pub enum AgentApprovalTarget {
    ShellTool,
    ToolResult,
    /// Canonical name of a registered shell command.
    Command(String),
}

impl AgentApprovalTarget {
    pub const SHELL_TOOL_NAME: &'static str = "shell_execute";
    pub const TOOL_RESULT_NAME: &'static str = "tool-result-sharing";

    pub fn name(&self) -> &str {
        match self {
            Self::ShellTool => Self::SHELL_TOOL_NAME,
            Self::ToolResult => Self::TOOL_RESULT_NAME,
            Self::Command(name) => name,
        }
    }

    pub(crate) fn default_rule(&self) -> AgentApprovalRule {
        match self {
            Self::ShellTool | Self::ToolResult => AgentApprovalRule::Allow,
            Self::Command(name) => AgentShellCommand::catalogue()
                .ok()
                .and_then(|commands| commands.iter().find(|command| command.name == *name))
                .map_or(AgentApprovalRule::Ask, Self::command_default),
        }
    }

    pub(crate) fn command_default(command: &AgentShellCommand) -> AgentApprovalRule {
        if command.registration.ask_by_default {
            AgentApprovalRule::Ask
        } else {
            AgentApprovalRule::Allow
        }
    }
}

impl fmt::Display for AgentApprovalTarget {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.name())
    }
}

impl FromStr for AgentApprovalTarget {
    type Err = Report;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim() {
            Self::SHELL_TOOL_NAME => Ok(Self::ShellTool),
            Self::TOOL_RESULT_NAME => Ok(Self::ToolResult),
            name => AgentShellCommand::resolve(name)
                .map(|command| Self::Command(command.name.clone()))
                .map_err(|error| {
                    error.wrap_err(format!("unknown agent approval target {value:?}"))
                }),
        }
    }
}

impl TryFrom<String> for AgentApprovalTarget {
    type Error = Report;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        value.parse()
    }
}

impl From<&AgentApprovalTarget> for String {
    fn from(value: &AgentApprovalTarget) -> Self {
        value.name().to_owned()
    }
}
