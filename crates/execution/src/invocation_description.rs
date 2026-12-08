use crate::InvocationPlan;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::InvocationConstraintValue;

/// An operation and its dependencies, which may describe calls before binding arguments.
pub struct InvocationDescription(pub(crate) InvocationPlan);

impl InvocationDescription {
    pub fn for_operation<T>(
        direct_effects: &'static [Effect],
        children: impl IntoIterator<Item = Self>,
    ) -> Self {
        Self(InvocationPlan::for_operation::<T>(
            direct_effects,
            children.into_iter().map(|child| child.0).collect(),
        ))
    }

    pub fn with_constraint<T: InvocationConstraintValue>(self, constraint: T) -> Self {
        Self(self.0.with_constraint(constraint))
    }

    pub fn with_local_constraint<T: InvocationConstraintValue>(self, constraint: T) -> Self {
        Self(self.0.with_local_constraint(constraint))
    }

    /// Collect the distinct effects of this operation and its dependencies.
    pub fn effects(&self) -> Vec<Effect> {
        fn collect(plan: &InvocationPlan, effects: &mut Vec<Effect>) {
            for &effect in plan.direct_effects() {
                if !effects.contains(&effect) {
                    effects.push(effect);
                }
            }
            for child in plan.children() {
                collect(child, effects);
            }
        }

        let mut effects = Vec::new();
        collect(&self.0, &mut effects);
        effects
    }
}

impl From<InvocationPlan> for InvocationDescription {
    fn from(plan: InvocationPlan) -> Self {
        Self(plan)
    }
}
