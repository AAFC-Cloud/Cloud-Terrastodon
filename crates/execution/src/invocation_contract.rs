use crate::InvocationDescription;
use crate::InvocationPlan;
use cloud_terrastodon_registry::Effect;

/// Describe an operation and its immediate dependencies before and after binding arguments.
pub struct InvocationContract<Arguments: ?Sized> {
    describe: fn(Option<&Arguments>) -> InvocationDescription,
}

impl<Arguments: ?Sized> InvocationContract<Arguments> {
    /// The description must include every possible dependency when arguments are absent.
    pub const fn new(describe: fn(Option<&Arguments>) -> InvocationDescription) -> Self {
        Self { describe }
    }

    /// Describe a dependency while building an enclosing operation's description.
    pub fn describe(&self, arguments: Option<&Arguments>) -> InvocationDescription {
        (self.describe)(arguments)
    }

    /// Collect the effects that may be reached before the arguments are known.
    pub fn possible_effects(&self) -> Vec<Effect> {
        self.describe(None).effects()
    }

    /// Build the plan for bound arguments.
    pub fn plan(&self, arguments: &Arguments) -> InvocationPlan {
        self.describe(Some(arguments)).0
    }
}
