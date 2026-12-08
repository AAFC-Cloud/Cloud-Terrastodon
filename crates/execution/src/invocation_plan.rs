use crate::InvocationDenied;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::TransitiveActionSubspaceSnapshot;
use cloud_terrastodon_registry::canonical_operation_name;
use facet::Shape;
use std::any::type_name;

/// The resolved action subspace, direct effects, and transitive child tree
/// authorized for one operation invocation.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct InvocationPlan {
    operation: String,
    subspace: String,
    direct_effects: Vec<Effect>,
    children: Vec<Self>,
}

impl InvocationPlan {
    /// Construct a plan directly from an expanded [`TransitiveActionSubspaceSnapshot`].
    pub fn from_snapshot(snapshot: TransitiveActionSubspaceSnapshot) -> Self {
        Self {
            operation: snapshot.operation,
            subspace: snapshot.subspace,
            direct_effects: snapshot.direct_effects,
            children: snapshot
                .children
                .into_iter()
                .map(Self::from_snapshot)
                .collect(),
        }
    }

    /// Convert this plan into a Facet-serializable [`TransitiveActionSubspaceSnapshot`].
    pub fn to_snapshot(&self) -> TransitiveActionSubspaceSnapshot {
        TransitiveActionSubspaceSnapshot {
            operation: self.operation.clone(),
            subspace: self.subspace.clone(),
            direct_effects: self.direct_effects.clone(),
            children: self.children.iter().map(Self::to_snapshot).collect(),
        }
    }

    /// Compatibility constructor for legacy `ExecutableRequest` implementations
    /// that have not yet migrated to [`crate::Operation`].
    pub fn for_operation<T>(direct_effects: &'static [Effect], children: Vec<Self>) -> Self {
        Self {
            operation: type_name::<T>().to_owned(),
            subspace: "default".to_owned(),
            direct_effects: direct_effects.to_vec(),
            children,
        }
    }

    /// Build a compatibility plan node keyed by a Facet shape's canonical operation name.
    pub fn for_shape(
        shape: &'static Shape,
        direct_effects: &'static [Effect],
        children: Vec<Self>,
    ) -> Self {
        Self {
            operation: canonical_operation_name(shape),
            subspace: "default".to_owned(),
            direct_effects: direct_effects.to_vec(),
            children,
        }
    }

    pub fn operation(&self) -> &str {
        &self.operation
    }

    pub fn subspace(&self) -> &str {
        &self.subspace
    }

    pub fn direct_effects(&self) -> &[Effect] {
        &self.direct_effects
    }

    pub fn children(&self) -> &[Self] {
        &self.children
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
        operation: &str,
        actual: Option<&Self>,
    ) -> Result<(), InvocationDenied> {
        let actual_snapshot = actual.map(Self::to_snapshot);
        self.to_snapshot()
            .admit_child(operation, actual_snapshot.as_ref())
            .map_err(InvocationDenied::new)
    }
}
