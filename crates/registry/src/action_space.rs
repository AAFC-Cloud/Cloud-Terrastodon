use crate::ActionSubspace;
use crate::ActionSubspaceEntry;
use crate::ActionSubspaceSpec;
use crate::Effect;
use crate::TransitiveActionSubspaceSnapshot;
use crate::canonical_operation_name;
use crate::describe_shape;
use crate::enumerate_action_subspaces;
use eyre::Result;
use eyre::bail;
use eyre::ensure;
use facet::Shape;

/// The full set of action subspaces declared by one operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActionSpace {
    pub operation_shape: &'static Shape,
    pub subspace_shape: &'static Shape,
    pub subspaces: Vec<ActionSubspaceEntry>,
}

impl ActionSpace {
    /// Walk every unit variant of `S` via Facet reflection and evaluate `spec`
    /// to assemble this operation's complete action space.
    pub fn build<S: ActionSubspace>(
        operation_shape: &'static Shape,
        spec: impl Fn(S) -> ActionSubspaceSpec,
    ) -> Result<Self> {
        let variants = enumerate_action_subspaces::<S>()?;
        let mut subspaces = Vec::with_capacity(variants.len());
        for variant in variants {
            let resolved = spec(variant.value);
            for child in &resolved.possible_children {
                child.resolve_variant()?;
            }
            subspaces.push(ActionSubspaceEntry {
                name: variant.name,
                index: variant.index,
                doc: variant.doc,
                direct_effects: resolved.direct_effects,
                possible_children: resolved.possible_children,
            });
        }
        Ok(Self {
            operation_shape,
            subspace_shape: S::SHAPE,
            subspaces,
        })
    }

    pub fn subspace(&self, name: &str) -> Option<&ActionSubspaceEntry> {
        self.subspaces.iter().find(|entry| entry.name == name)
    }

    pub fn subspace_by_index(&self, index: usize) -> Option<&ActionSubspaceEntry> {
        self.subspaces.iter().find(|entry| entry.index == index)
    }

    /// Expand one subspace into a serializable transitive snapshot by resolving
    /// child operations through `lookup`, rejecting cycles and mismatched subspaces.
    pub fn expand_snapshot<'lookup>(
        &self,
        subspace_index: usize,
        lookup: &impl Fn(&'static Shape) -> Result<&'lookup Self>,
    ) -> Result<TransitiveActionSubspaceSnapshot> {
        let mut active = Vec::new();
        self.expand_node(subspace_index, lookup, &mut active)
    }

    /// Collect the union of direct and transitive effects across every subspace
    /// in this action space.
    pub fn possible_effects<'lookup>(
        &self,
        lookup: &impl Fn(&'static Shape) -> Result<&'lookup Self>,
    ) -> Result<Vec<Effect>> {
        let mut effects = Vec::new();
        for entry in &self.subspaces {
            let snapshot = self.expand_snapshot(entry.index, lookup)?;
            for effect in snapshot.transitive_effects() {
                if !effects.contains(&effect) {
                    effects.push(effect);
                }
            }
        }
        Ok(effects)
    }

    /// True when at least one subspace in this action space is transitively read-only.
    pub fn has_read_only_subspace<'lookup>(
        &self,
        lookup: &impl Fn(&'static Shape) -> Result<&'lookup Self>,
    ) -> Result<bool> {
        Ok(!self.read_only_subspaces(lookup)?.is_empty())
    }

    /// Return every subspace entry whose transitive effects are read-only.
    pub fn read_only_subspaces<'a, 'lookup>(
        &'a self,
        lookup: &impl Fn(&'static Shape) -> Result<&'lookup Self>,
    ) -> Result<Vec<&'a ActionSubspaceEntry>> {
        let mut entries = Vec::new();
        for entry in &self.subspaces {
            if self.expand_snapshot(entry.index, lookup)?.is_read_only() {
                entries.push(entry);
            }
        }
        Ok(entries)
    }

    fn expand_node<'lookup>(
        &self,
        subspace_index: usize,
        lookup: &impl Fn(&'static Shape) -> Result<&'lookup Self>,
        active: &mut Vec<(&'static Shape, usize)>,
    ) -> Result<TransitiveActionSubspaceSnapshot> {
        let Some(entry) = self.subspace_by_index(subspace_index) else {
            bail!(
                "subspace index {subspace_index} does not exist on {}",
                describe_shape(self.operation_shape)
            );
        };
        let key = (self.operation_shape, entry.index);
        if active.contains(&key) {
            bail!(
                "cyclic action subspace dependency at {}::{}",
                describe_shape(self.operation_shape),
                entry.name
            );
        }
        active.push(key);
        let mut children = Vec::with_capacity(entry.possible_children.len());
        for child_ref in &entry.possible_children {
            let (child_name, child_index) = child_ref.resolve_variant()?;
            let child_space = lookup(child_ref.operation_shape)?;
            ensure!(
                child_space
                    .subspace_shape
                    .is_shape(child_ref.subspace_shape),
                "child reference {}::{} uses subspace enum {}, expected {}",
                describe_shape(child_ref.operation_shape),
                child_name,
                describe_shape(child_ref.subspace_shape),
                describe_shape(child_space.subspace_shape),
            );
            children.push(child_space.expand_node(child_index, lookup, active)?);
        }
        active.pop();
        Ok(TransitiveActionSubspaceSnapshot {
            operation: canonical_operation_name(self.operation_shape),
            subspace: entry.name.to_owned(),
            direct_effects: entry.direct_effects.to_vec(),
            children,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ActionSubspaceRef;
    use crate::SingleActionSubspace;
    use facet::Facet;

    #[derive(Facet)]
    struct ListRequest;

    #[derive(Facet)]
    struct DeleteRequest;

    #[derive(Facet)]
    struct PruneRequest;

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Facet)]
    #[facet(rename_all = "kebab-case")]
    #[repr(u8)]
    enum PruneSubspace {
        /// Inspect candidates without deleting folders.
        DryRun,
        /// Inspect and delete empty folders.
        Prune,
    }

    impl ActionSubspace for PruneSubspace {}

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Facet)]
    #[repr(u8)]
    enum InvalidPayloadSubspace {
        WithData(u8),
    }

    impl ActionSubspace for InvalidPayloadSubspace {}

    #[test]
    fn unit_variant_subspaces_expand_transitively_and_detect_drift() -> Result<()> {
        let list_space = ActionSpace::build::<SingleActionSubspace>(ListRequest::SHAPE, |_| {
            ActionSubspaceSpec::leaf(&[Effect::Read])
        })?;
        let delete_space =
            ActionSpace::build::<SingleActionSubspace>(DeleteRequest::SHAPE, |_| {
                ActionSubspaceSpec::leaf(&[Effect::Write])
            })?;
        let prune_space =
            ActionSpace::build::<PruneSubspace>(PruneRequest::SHAPE, |mode| match mode {
                PruneSubspace::DryRun => ActionSubspaceSpec::new(
                    &[],
                    [ActionSubspaceRef::default_of_shape(ListRequest::SHAPE)],
                ),
                PruneSubspace::Prune => ActionSubspaceSpec::new(
                    &[],
                    [
                        ActionSubspaceRef::default_of_shape(ListRequest::SHAPE),
                        ActionSubspaceRef::default_of_shape(DeleteRequest::SHAPE),
                    ],
                ),
            })?;

        let dry_run_entry = prune_space.subspace("dry-run").unwrap();
        assert!(
            dry_run_entry
                .doc
                .iter()
                .any(|line| line.contains("without deleting"))
        );

        let lookup = |shape: &'static Shape| -> Result<&ActionSpace> {
            if shape.is_shape(ListRequest::SHAPE) {
                Ok(&list_space)
            } else if shape.is_shape(DeleteRequest::SHAPE) {
                Ok(&delete_space)
            } else if shape.is_shape(PruneRequest::SHAPE) {
                Ok(&prune_space)
            } else {
                bail!("unknown shape {}", describe_shape(shape));
            }
        };

        assert!(prune_space.has_read_only_subspace(&lookup)?);
        assert_eq!(
            prune_space.possible_effects(&lookup)?,
            vec![Effect::Read, Effect::Write]
        );

        let dry_run = prune_space.expand_snapshot(0, &lookup)?;
        assert!(dry_run.is_read_only());
        assert_eq!(dry_run.transitive_effects(), vec![Effect::Read]);

        let mutating = prune_space.expand_snapshot(1, &lookup)?;
        assert!(!mutating.is_read_only());
        assert_eq!(
            mutating.transitive_effects(),
            vec![Effect::Read, Effect::Write]
        );

        // An older dry-run snapshot must fail closed against a mutating or expanded plan.
        assert!(dry_run.covers(&dry_run).is_ok());
        assert!(dry_run.covers(&mutating).is_err());

        let mut upgraded = dry_run.clone();
        upgraded.children.push(TransitiveActionSubspaceSnapshot {
            operation: canonical_operation_name(DeleteRequest::SHAPE),
            subspace: "default".to_owned(),
            direct_effects: vec![Effect::Write],
            children: Vec::new(),
        });
        let error = dry_run.covers(&upgraded).unwrap_err();
        assert!(error.contains("unapproved child call"), "{error}");
        Ok(())
    }

    #[test]
    fn non_unit_subspace_variants_are_rejected() {
        let error = ActionSpace::build::<InvalidPayloadSubspace>(PruneRequest::SHAPE, |_| {
            ActionSubspaceSpec::leaf(&[])
        })
        .unwrap_err();
        assert!(error.to_string().contains("unit variant"), "{error:#}");
    }
}
