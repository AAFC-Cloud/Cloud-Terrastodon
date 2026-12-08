use crate::InvocationDenied;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::InvocationConstraintValue;
use cloud_terrastodon_registry::InvocationConstraints;
use std::any::type_name;

/// The direct effects and immediate children authorized for one operation.
///
/// Build plans solely from bound arguments or a conservative description of
/// calls whose arguments will become known during execution.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct InvocationPlan {
    operation: &'static str,
    direct_effects: &'static [Effect],
    children: Vec<Self>,
    constraints: InvocationConstraints,
}

impl InvocationPlan {
    pub fn for_operation<T>(direct_effects: &'static [Effect], children: Vec<Self>) -> Self {
        Self {
            operation: type_name::<T>(),
            direct_effects,
            children,
            constraints: InvocationConstraints::default(),
        }
    }

    pub fn operation(&self) -> &'static str {
        self.operation
    }

    pub fn direct_effects(&self) -> &'static [Effect] {
        self.direct_effects
    }

    pub fn children(&self) -> &[Self] {
        &self.children
    }

    /// Bind a typed argument throughout the request tree.
    pub fn with_constraint<T: InvocationConstraintValue>(self, constraint: T) -> Self {
        self.with_constraints(&InvocationConstraints::default().with(constraint))
    }

    /// Bind a typed argument to this operation. Its children keep their own scope.
    pub fn with_local_constraint<T: InvocationConstraintValue>(mut self, constraint: T) -> Self {
        self.constraints = self.constraints.with(constraint);
        self
    }

    pub fn with_constraints(mut self, constraints: &InvocationConstraints) -> Self {
        self.bind_constraints(constraints);
        self
    }

    fn bind_constraints(&mut self, constraints: &InvocationConstraints) {
        self.constraints.extend(constraints);
        for child in &mut self.children {
            child.bind_constraints(constraints);
        }
    }

    pub fn is_read_only(&self) -> bool {
        self.direct_effects
            .iter()
            .all(|effect| *effect == Effect::Read)
            && self.children.iter().all(Self::is_read_only)
    }

    pub fn has_effects(&self) -> bool {
        !self.direct_effects.is_empty() || self.children.iter().any(Self::has_effects)
    }

    pub(crate) fn admit_child(
        &self,
        operation: &'static str,
        actual: Option<&Self>,
    ) -> Result<(), InvocationDenied> {
        let path = format!("{} → {operation}", self.operation);
        let mut candidates = self
            .children
            .iter()
            .filter(|child| child.operation == operation);
        let Some(first) = candidates.next() else {
            return Err(InvocationDenied::new(format!(
                "Undeclared child call {path}"
            )));
        };
        let Some(actual) = actual.filter(|actual| actual.operation == operation) else {
            return Err(InvocationDenied::new(format!(
                "Missing invocation contract for {path}"
            )));
        };
        Self::admit_candidate(first, candidates, actual, &path)
    }

    fn admit_candidate<'a>(
        first: &Self,
        mut alternatives: impl Iterator<Item = &'a Self>,
        actual: &Self,
        path: &str,
    ) -> Result<(), InvocationDenied> {
        let first = first.covers(actual, path);
        if first.is_ok() || alternatives.any(|candidate| candidate.covers(actual, path).is_ok()) {
            return Ok(());
        }
        first
    }

    fn covers(&self, actual: &Self, path: &str) -> Result<(), InvocationDenied> {
        if let Some(name) = self.constraints.mismatch(&actual.constraints) {
            return Err(InvocationDenied::new(format!(
                "Unapproved {name} in {path}"
            )));
        }
        for effect in actual.direct_effects {
            if !self.direct_effects.contains(effect) {
                return Err(InvocationDenied::new(format!(
                    "Unapproved {effect:?} effect in {path}"
                )));
            }
        }
        for child in &actual.children {
            let path = format!("{path} → {}", child.operation);
            let mut candidates = self
                .children
                .iter()
                .filter(|approved| approved.operation == child.operation);
            let Some(first) = candidates.next() else {
                return Err(InvocationDenied::new(format!(
                    "Undeclared child call {path}"
                )));
            };
            Self::admit_candidate(first, candidates, child, &path)?;
        }
        Ok(())
    }
}
