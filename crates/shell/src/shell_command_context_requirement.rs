use crate::CloudTerrastodonShellContext;
use crate::ShellContextKind;
use cloud_terrastodon_registry::describe_shape;
use cloud_terrastodon_registry::registered_contracts;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;
use facet::Shape;
use std::collections::HashMap;
use std::fmt;
use std::sync::LazyLock;

/// Declarative context and approval-policy contract attached to a registered
/// shell command argument shape.
///
/// Fields are private so `command_shape` remains bound to the type passed to
/// [`Self::new`] when validated against the linked registry catalog.
#[derive(Clone, Copy)]
pub struct ShellCommandContextRequirement {
    command_shape: &'static Shape,
    required_contexts: &'static [ShellContextKind],
    local_rule_evaluation: bool,
    rule_management: bool,
    writes_approval_rules: bool,
    requires_interactive_approval: bool,
    renames_chat_thread: bool,
}

impl fmt::Debug for ShellCommandContextRequirement {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ShellCommandContextRequirement")
            .field("command", &describe_shape(self.command_shape))
            .field("required_contexts", &self.required_contexts)
            .field("local_rule_evaluation", &self.local_rule_evaluation)
            .field("rule_management", &self.rule_management)
            .field("writes_approval_rules", &self.writes_approval_rules)
            .field(
                "requires_interactive_approval",
                &self.requires_interactive_approval,
            )
            .field("renames_chat_thread", &self.renames_chat_thread)
            .finish()
    }
}

impl ShellCommandContextRequirement {
    /// Start a context requirement contract for the given command argument type.
    pub const fn new<T: Facet<'static> + 'static>() -> Self {
        Self {
            command_shape: T::SHAPE,
            required_contexts: &[],
            local_rule_evaluation: false,
            rule_management: false,
            writes_approval_rules: false,
            requires_interactive_approval: false,
            renames_chat_thread: false,
        }
    }

    /// Require at least one of the listed shell contexts for visibility and execution.
    pub const fn with_required_contexts(mut self, contexts: &'static [ShellContextKind]) -> Self {
        self.required_contexts = contexts;
        self
    }

    /// Allow this command inside the isolated rule-evaluation subshell despite local effects.
    pub const fn with_local_rule_evaluation(mut self, value: bool) -> Self {
        self.local_rule_evaluation = value;
        self
    }

    /// Mark this command as inspecting, testing, or modifying shared approval rules.
    pub const fn with_rule_management(mut self, value: bool) -> Self {
        self.rule_management = value;
        self
    }

    /// Mark this command as proposing or writing changes to the saved approval policy.
    pub const fn with_writes_approval_rules(mut self, value: bool) -> Self {
        self.writes_approval_rules = value;
        self
    }

    /// Require explicit user confirmation even when a saved approval rule would allow execution.
    pub const fn with_requires_interactive_approval(mut self, value: bool) -> Self {
        self.requires_interactive_approval = value;
        self
    }

    /// Mark this command as renaming an open Agent Chat thread.
    pub const fn with_renames_chat_thread(mut self, value: bool) -> Self {
        self.renames_chat_thread = value;
        self
    }

    /// The reflected Facet shape of the command arguments bound to this contract.
    pub const fn command_shape(&self) -> &'static Shape {
        self.command_shape
    }

    /// Context kinds of which at least one must be active, or empty when unrestricted.
    pub const fn required_contexts(&self) -> &'static [ShellContextKind] {
        self.required_contexts
    }

    /// Whether this command is explicitly admitted inside the isolated rule-evaluation subshell.
    pub const fn is_local_rule_evaluation(&self) -> bool {
        self.local_rule_evaluation
    }

    /// Whether this command inspects, tests, or writes shared approval rules.
    pub const fn is_rule_management(&self) -> bool {
        self.rule_management
    }

    /// Whether invoking this command writes to the saved approval policy.
    pub const fn writes_approval_rules(&self) -> bool {
        self.writes_approval_rules
    }

    /// Whether invoking this command always requires interactive confirmation.
    pub const fn requires_interactive_approval(&self) -> bool {
        self.requires_interactive_approval
    }

    /// Whether invoking this command renames an open Agent Chat thread.
    pub const fn renames_chat_thread(&self) -> bool {
        self.renames_chat_thread
    }

    /// Return whether this requirement is satisfied by the supplied shell context.
    pub fn is_available_in(&self, context: &CloudTerrastodonShellContext) -> bool {
        self.required_contexts.is_empty()
            || self
                .required_contexts
                .iter()
                .any(|required| context.has(*required))
    }

    /// Derive the interactive-review rule from the registered contracts.
    pub(crate) fn interactive_operations() -> Result<Vec<String>> {
        let mut operations = Vec::new();
        for contract in registered_contracts::<Self>() {
            let (thing, requirement) = contract?;
            if requirement.requires_interactive_approval() || requirement.writes_approval_rules() {
                operations.push(cloud_terrastodon_registry::canonical_operation_name(
                    thing.shape,
                ));
            }
        }
        operations.sort();
        operations.dedup();
        Ok(operations)
    }

    /// Look up the registered context requirement for a command argument shape.
    pub fn for_shape(shape: &'static Shape) -> Result<Option<&'static Self>> {
        static CATALOGUE: LazyLock<
            Result<HashMap<&'static Shape, &'static ShellCommandContextRequirement>>,
        > = LazyLock::new(|| {
            let mut catalogue = HashMap::new();
            for entry in registered_contracts::<ShellCommandContextRequirement>() {
                let (thing, requirement) = entry?;
                ensure!(
                    thing.shape.is_shape(requirement.command_shape),
                    "shell command context requirement binds {}, but its contract targets {thing}",
                    describe_shape(requirement.command_shape),
                );
                ensure!(
                    catalogue.insert(thing.shape, requirement).is_none(),
                    "multiple ShellCommandContextRequirement contracts for {thing}"
                );
            }
            Ok(catalogue)
        });
        Ok(CATALOGUE
            .as_ref()
            .map_err(|error| eyre!("{error:#}"))?
            .get(shape)
            .copied())
    }
}

/// Register a [`ShellCommandContextRequirement`] contract for an independently
/// registered command argument `Thing`.
#[macro_export]
macro_rules! register_shell_command_context {
    ($command:ty, $requirement:expr $(,)?) => {
        const _: () = {
            static REQUIREMENT: $crate::ShellCommandContextRequirement = $requirement;
            #[$crate::__linkme::distributed_slice($crate::__registry::CONTRACT_REGISTRATION_POINTS)]
            #[linkme(crate = $crate::__linkme)]
            static SHELL_COMMAND_CONTEXT: $crate::__registry::ContractRegistration =
                $crate::__registry::ContractRegistration::of::<
                    $command,
                    $crate::ShellCommandContextRequirement,
                >(
                    &REQUIREMENT,
                    $crate::__registry::RegistrationSite::new(::core::file!(), ::core::line!()),
                );
        };
    };
}
