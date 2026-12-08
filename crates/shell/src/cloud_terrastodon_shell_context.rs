use crate::ShellCommandContextRequirement;
use crate::ShellContextKind;
use cloud_terrastodon_registry::describe_shape;
use eyre::Result;
use eyre::bail;
use facet::Facet;
use facet::Shape;
use std::collections::BTreeSet;

/// The active execution context of a Cloud Terrastodon shell session.
///
/// Context capabilities govern which commands are visible in discovery and
/// permitted to execute via [`ShellCommandContextRequirement`] contracts.
#[derive(Debug, Clone, Default, PartialEq, Eq, Facet)]
pub struct CloudTerrastodonShellContext {
    /// Active capability kinds for the current shell session.
    pub contexts: BTreeSet<ShellContextKind>,
}

impl CloudTerrastodonShellContext {
    /// Construct a shell context from an explicit set of active context kinds.
    pub fn new(contexts: impl IntoIterator<Item = ShellContextKind>) -> Self {
        Self {
            contexts: contexts.into_iter().collect(),
        }
    }

    /// Context for an interactive terminal session with a human shell workspace.
    pub fn terminal() -> Self {
        Self::new([
            ShellContextKind::ShellWorkspace,
            ShellContextKind::InteractiveTerminal,
        ])
    }

    /// Context for a human shell notebook with workspace variables.
    pub fn notebook() -> Self {
        Self::new([ShellContextKind::ShellWorkspace])
    }

    /// Context for an Agent Chat session.
    ///
    /// Adds [`ShellContextKind::AgentChatThread`] when a thread is open and
    /// [`ShellContextKind::RuleRefinement`] when rule refinement is active.
    /// Never includes [`ShellContextKind::ShellWorkspace`] or
    /// [`ShellContextKind::RuleEvaluation`].
    pub fn agent_chat(has_thread: bool, rule_refinement: bool) -> Self {
        let mut context = Self::default();
        if has_thread {
            context.contexts.insert(ShellContextKind::AgentChatThread);
        }
        if rule_refinement {
            context.contexts.insert(ShellContextKind::RuleRefinement);
        }
        context
    }

    /// Context for the isolated constrained rule-evaluation subshell.
    pub fn rule_evaluation() -> Self {
        Self::new([ShellContextKind::RuleEvaluation])
    }

    /// Return whether this shell context includes the given capability kind.
    pub fn has(&self, kind: ShellContextKind) -> bool {
        self.contexts.contains(&kind)
    }

    /// Return a copy of this context with the given capability kind enabled.
    pub fn with(mut self, kind: ShellContextKind) -> Self {
        self.contexts.insert(kind);
        self
    }

    /// Verify that this shell context satisfies the supplied requirement.
    pub fn supports(&self, requirement: &ShellCommandContextRequirement) -> Result<()> {
        if requirement.is_available_in(self) {
            return Ok(());
        }
        let shape = describe_shape(requirement.command_shape());
        self.bail_unsupported(&shape, requirement.required_contexts())
    }

    /// Return whether the command identified by `shape` is allowed in this context.
    pub fn allows_shape(&self, shape: &'static Shape) -> Result<bool> {
        Ok(ShellCommandContextRequirement::for_shape(shape)?
            .is_none_or(|requirement| requirement.is_available_in(self)))
    }

    /// Verify that the named command identified by `shape` is allowed in this context.
    pub fn require_shape(&self, command_name: &str, shape: &'static Shape) -> Result<()> {
        let Some(requirement) = ShellCommandContextRequirement::for_shape(shape)? else {
            return Ok(());
        };
        if requirement.is_available_in(self) {
            return Ok(());
        }
        self.bail_unsupported(command_name, requirement.required_contexts())
    }

    fn bail_unsupported(&self, command_label: &str, required: &[ShellContextKind]) -> Result<()> {
        let required_description = match required {
            [single] => format!("requires {single}"),
            multiple => {
                let joined = multiple
                    .iter()
                    .copied()
                    .map(ShellContextKind::as_str)
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("requires one of: {joined}")
            }
        };
        let active = if self.contexts.is_empty() {
            "none".to_owned()
        } else {
            self.contexts
                .iter()
                .copied()
                .map(ShellContextKind::as_str)
                .collect::<Vec<_>>()
                .join(", ")
        };
        bail!(
            "{command_label} is unavailable in this shell context ({required_description}; active: {active})"
        );
    }
}

cloud_terrastodon_registry::register_thing!(CloudTerrastodonShellContext);
