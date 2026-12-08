use crate::InvocationConstraintValue;
use crate::invocation_constraint::InvocationConstraint;
use std::fmt;

/// The typed argument bindings for an invocation or a reviewed credential scope.
#[derive(Clone, Default)]
pub struct InvocationConstraints {
    bindings: Vec<InvocationConstraint>,
}

impl InvocationConstraints {
    pub fn with<T: InvocationConstraintValue>(mut self, value: T) -> Self {
        self.bind(InvocationConstraint::new(value));
        self
    }

    pub fn extend(&mut self, bindings: &Self) {
        for binding in &bindings.bindings {
            self.bind(binding.clone());
        }
    }

    fn bind(&mut self, binding: InvocationConstraint) {
        if let Some(previous) = self
            .bindings
            .iter_mut()
            .find(|previous| previous.same_kind(&binding))
        {
            *previous = binding;
        } else {
            self.bindings.push(binding);
        }
    }

    /// Find a required binding that differs or is absent in the actual call.
    pub fn mismatch<'a>(&'a self, actual: &Self) -> Option<&'a str> {
        self.bindings
            .iter()
            .find(|binding| !actual.bindings.contains(binding))
            .map(|binding| binding.kind.name)
    }
}

impl PartialEq for InvocationConstraints {
    fn eq(&self, other: &Self) -> bool {
        self.bindings.len() == other.bindings.len() && self.mismatch(other).is_none()
    }
}

impl Eq for InvocationConstraints {}

impl fmt::Debug for InvocationConstraints {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, formatter)
    }
}

impl fmt::Display for InvocationConstraints {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (index, binding) in self.bindings.iter().enumerate() {
            if index > 0 {
                formatter.write_str(" · ")?;
            }
            binding.fmt(formatter)?;
        }
        Ok(())
    }
}
