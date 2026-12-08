use crate::InvocationDenied;
use crate::InvocationPlan;
use facet_reflect::Peek;

/// An application's policy on concrete calls entering its executor.
pub trait InvocationPolicy: Send + Sync {
    /// A registered operation supplies its reflected arguments and action plan.
    /// Check for missing metadata when deciding how to admit a legacy request.
    fn check(
        &self,
        arguments: Option<Peek<'_, '_>>,
        plan: Option<&InvocationPlan>,
    ) -> Result<(), InvocationDenied>;
}
