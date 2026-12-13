use facet::Facet;
use std::fmt;

/// A capability or session context that governs which Cloud Terrastodon shell
/// commands are visible and permitted to execute in a host session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum ShellContextKind {
    /// Human notebook or terminal session with workspace variables and iteration/diff.
    ShellWorkspace,
    /// Open Agent Chat thread supporting thread title rename.
    AgentChatThread,
    /// Agent Chat permission refinement session allowing rule inspection and proposals.
    RuleRefinement,
    /// Isolated constrained `ct` shell rule-evaluation subshell.
    RuleEvaluation,
    /// Interactive terminal UI commands.
    InteractiveTerminal,
    /// Egui desktop window commands.
    EguiWindow,
}

impl ShellContextKind {
    /// Canonical kebab-case label for diagnostics and display.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ShellWorkspace => "shell-workspace",
            Self::AgentChatThread => "agent-chat-thread",
            Self::RuleRefinement => "rule-refinement",
            Self::RuleEvaluation => "rule-evaluation",
            Self::InteractiveTerminal => "interactive-terminal",
            Self::EguiWindow => "egui-window",
        }
    }
}

impl fmt::Display for ShellContextKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

cloud_terrastodon_registry::register_thing!(ShellContextKind);
