use crate::ActionSubspace;
use facet::Facet;

/// Reusable single-mode action subspace for operations whose effects and
/// possible children do not vary by mode flags or selector forms.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum SingleActionSubspace {
    #[default]
    Default,
}

impl ActionSubspace for SingleActionSubspace {}

crate::register_thing!(SingleActionSubspace);
