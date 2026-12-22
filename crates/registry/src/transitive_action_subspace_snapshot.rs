use crate::Effect;
use crate::FunctionKind;
use crate::FunctionTraitContract;
use facet::Facet;

/// Pure Facet-serializable snapshot of one resolved action subspace and its
/// transitive possible child operations.
///
/// Embedded inside persisted authorization permits so later app updates that add
/// a child operation or escalate effects cannot silently widen an older grant.
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
pub struct TransitiveActionSubspaceSnapshot {
    pub operation: String,
    pub subspace: String,
    pub direct_effects: Vec<Effect>,
    pub children: Vec<Self>,
}

crate::register_fn_ref!(
    TransitiveActionSubspaceSnapshot => bool,
    kind = FunctionKind::Projection,
    label = "read_only",
    trait_contract = FunctionTraitContract::Inherent,
    infallible = TransitiveActionSubspaceSnapshot::is_read_only,
);

crate::register_fn_ref!(
    TransitiveActionSubspaceSnapshot => Vec<Effect>,
    kind = FunctionKind::Projection,
    label = "transitive_effects",
    trait_contract = FunctionTraitContract::Inherent,
    infallible = TransitiveActionSubspaceSnapshot::transitive_effects,
);

impl TransitiveActionSubspaceSnapshot {
    /// Collect every distinct effect reachable across this snapshot tree.
    pub fn transitive_effects(&self) -> Vec<Effect> {
        fn collect(node: &TransitiveActionSubspaceSnapshot, effects: &mut Vec<Effect>) {
            for &effect in &node.direct_effects {
                if !effects.contains(&effect) {
                    effects.push(effect);
                }
            }
            for child in &node.children {
                collect(child, effects);
            }
        }

        let mut effects = Vec::new();
        collect(self, &mut effects);
        effects
    }

    /// True when every direct and transitive effect in this tree is read-only.
    pub fn is_read_only(&self) -> bool {
        self.direct_effects
            .iter()
            .all(|effect| *effect == Effect::Read)
            && self.children.iter().all(Self::is_read_only)
    }

    /// True when this node or any reachable child declares at least one effect.
    pub fn has_effects(&self) -> bool {
        !self.direct_effects.is_empty() || self.children.iter().any(Self::has_effects)
    }

    /// Verify that `actual` is covered by this snapshotted permit tree.
    ///
    /// Returns a diagnostic describing the first unapproved operation, subspace,
    /// direct effect, or newly added child that exceeds this snapshot.
    pub fn covers(&self, actual: &Self) -> Result<(), String> {
        self.covers_at(actual, &actual.operation)
    }

    /// Admit a direct child execution against this approved parent snapshot and
    /// return the matching approved child subtree for nested grandchildren.
    pub fn resolve_admitted_child(
        &self,
        operation: &str,
        actual: Option<&Self>,
    ) -> Result<&Self, String> {
        let path = format!("{} → {operation}", self.operation);
        let mut candidates = self
            .children
            .iter()
            .filter(|child| child.operation == operation);
        let Some(first) = candidates.next() else {
            return Err(format!("Undeclared child call {path}"));
        };
        let Some(actual) = actual.filter(|actual| actual.operation == operation) else {
            return Err(format!("Missing invocation contract for {path}"));
        };
        let first_result = first.covers_at(actual, &path);
        if first_result.is_ok() {
            return Ok(first);
        }
        for candidate in candidates {
            if candidate.covers_at(actual, &path).is_ok() {
                return Ok(candidate);
            }
        }
        Err(first_result.err().unwrap_or_else(|| {
            format!("Unapproved child call {path}")
        }))
    }

    /// Admit a direct child execution against this approved parent snapshot.
    pub fn admit_child(&self, operation: &str, actual: Option<&Self>) -> Result<(), String> {
        self.resolve_admitted_child(operation, actual).map(|_| ())
    }

    fn admit_candidate<'a>(
        first: &Self,
        mut alternatives: impl Iterator<Item = &'a Self>,
        actual: &Self,
        path: &str,
    ) -> Result<(), String> {
        let first = first.covers_at(actual, path);
        if first.is_ok()
            || alternatives.any(|candidate| candidate.covers_at(actual, path).is_ok())
        {
            return Ok(());
        }
        first
    }

    fn covers_at(&self, actual: &Self, path: &str) -> Result<(), String> {
        if self.operation != actual.operation {
            return Err(format!(
                "operation mismatch at {path}: permit covers {}, actual is {}",
                self.operation, actual.operation
            ));
        }
        if self.subspace != actual.subspace {
            return Err(format!(
                "subspace mismatch at {path}: permit covers {}, actual is {}",
                self.subspace, actual.subspace
            ));
        }
        for effect in &actual.direct_effects {
            if !self.direct_effects.contains(effect) {
                return Err(format!("Unapproved {effect:?} effect in {path}"));
            }
        }
        for child in &actual.children {
            let child_path = format!("{path} → {}::{}", child.operation, child.subspace);
            let mut candidates = self
                .children
                .iter()
                .filter(|permitted| permitted.operation == child.operation);
            let Some(first) = candidates.next() else {
                return Err(format!("unapproved child call {child_path}"));
            };
            Self::admit_candidate(first, candidates, child, &child_path)?;
        }
        Ok(())
    }
}

crate::register_thing!(TransitiveActionSubspaceSnapshot);
