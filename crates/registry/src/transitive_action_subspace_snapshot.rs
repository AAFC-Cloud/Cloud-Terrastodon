use crate::Effect;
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
                return Err(format!("unapproved {effect:?} effect in {path}"));
            }
        }
        for child in &actual.children {
            let child_path = format!("{path} → {}::{}", child.operation, child.subspace);
            let matching = self.children.iter().find(|permitted| {
                permitted.operation == child.operation && permitted.subspace == child.subspace
            });
            let Some(permitted) = matching else {
                return Err(format!("unapproved child call {child_path}"));
            };
            permitted.covers_at(child, &child_path)?;
        }
        Ok(())
    }
}

crate::register_thing!(TransitiveActionSubspaceSnapshot);
