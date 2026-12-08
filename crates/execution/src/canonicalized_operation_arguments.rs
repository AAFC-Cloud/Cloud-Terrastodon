use crate::CanonicalOperationArguments;
use crate::PresentedOperationArguments;
use facet::Facet;

/// Combined result of locally canonicalizing an operation's reflected arguments.
///
/// Pairs the structural [`CanonicalOperationArguments`] used for authorization
/// equivalence with the [`PresentedOperationArguments`] slots rendered in
/// approval interfaces.
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
pub struct CanonicalizedOperationArguments {
    pub canonical: CanonicalOperationArguments,
    pub presented: PresentedOperationArguments,
}

cloud_terrastodon_registry::register_thing!(CanonicalizedOperationArguments);
