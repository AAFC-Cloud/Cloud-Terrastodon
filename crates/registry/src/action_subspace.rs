use crate::ActionSubspaceVariant;
use crate::describe_shape;
use eyre::Result;
use eyre::WrapErr;
use eyre::bail;
use eyre::ensure;
use facet::Facet;
use facet::StructKind;
use facet::Type;
use facet::UserType;
use facet_reflect::Partial;
use facet_reflect::Peek;
use std::fmt::Debug;

/// A unit-variant [`Facet`] enum enumerating the distinct behavioral modes
/// (action subspaces) of an operation.
///
/// Ordinary single-mode operations reuse [`crate::SingleActionSubspace`].
/// Multi-mode operations (such as `--dry-run` vs mutating execution, or
/// project-by-ID vs project-by-name resolution) define a small domain enum
/// whose variant doc comments describe each subspace for catalogs and UIs.
pub trait ActionSubspace: Facet<'static> + Copy + Eq + Debug + Send + Sync + 'static {}

/// Validate that `S` is a nonempty unit-variant Facet enum and construct each
/// variant along with its reflected name and doc comments.
pub fn enumerate_action_subspaces<S: ActionSubspace>() -> Result<Vec<ActionSubspaceVariant<S>>> {
    let Type::User(UserType::Enum(enumeration)) = S::SHAPE.ty else {
        bail!(
            "action subspace {} must be an enum",
            describe_shape(S::SHAPE)
        );
    };
    ensure!(
        !enumeration.variants.is_empty(),
        "action subspace {} must declare at least one variant",
        describe_shape(S::SHAPE),
    );
    let mut variants = Vec::with_capacity(enumeration.variants.len());
    for (index, variant) in enumeration.variants.iter().enumerate() {
        ensure!(
            variant.data.kind == StructKind::Unit && variant.data.fields.is_empty(),
            "action subspace {}::{} must be a unit variant without fields",
            describe_shape(S::SHAPE),
            variant.effective_name(),
        );
        let value = Partial::alloc_owned::<S>()
            .wrap_err_with(|| format!("allocating action subspace {}", describe_shape(S::SHAPE)))?
            .select_nth_variant(index)
            .wrap_err_with(|| {
                format!(
                    "selecting variant {} on {}",
                    variant.effective_name(),
                    describe_shape(S::SHAPE)
                )
            })?
            .build()
            .wrap_err_with(|| {
                format!(
                    "building variant {} on {}",
                    variant.effective_name(),
                    describe_shape(S::SHAPE)
                )
            })?
            .materialize::<S>()
            .wrap_err_with(|| {
                format!(
                    "materializing variant {} on {}",
                    variant.effective_name(),
                    describe_shape(S::SHAPE)
                )
            })?;
        variants.push(ActionSubspaceVariant {
            value,
            index,
            name: variant.effective_name(),
            doc: variant.doc,
        });
    }
    Ok(variants)
}

/// Resolve the reflected name and index of a concrete unit-variant subspace value.
pub fn action_subspace_variant<S: ActionSubspace>(value: S) -> Result<(&'static str, usize)> {
    let enumeration = Peek::new(&value).into_enum().wrap_err_with(|| {
        format!(
            "action subspace {} must be an enum",
            describe_shape(S::SHAPE)
        )
    })?;
    let variant = enumeration.active_variant().wrap_err_with(|| {
        format!(
            "reading active variant of action subspace {}",
            describe_shape(S::SHAPE)
        )
    })?;
    ensure!(
        variant.data.kind == StructKind::Unit && variant.data.fields.is_empty(),
        "action subspace {}::{} must be a unit variant without fields",
        describe_shape(S::SHAPE),
        variant.effective_name(),
    );
    let index = enumeration.variant_index().wrap_err_with(|| {
        format!(
            "reading variant index of action subspace {}",
            describe_shape(S::SHAPE)
        )
    })?;
    Ok((variant.effective_name(), index))
}
