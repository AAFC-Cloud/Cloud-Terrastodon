use crate::CanonicalOperationArguments;
use facet::Facet;

/// Rule describing how an authorization permit matches an operation's
/// canonicalized arguments.
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum OperationAuthorizationArgumentMatch {
    /// Permit applies regardless of the invocation's concrete arguments.
    AnyArguments,
    /// Permit applies only when the invocation's canonicalized arguments are
    /// structurally equal to the recorded arguments.
    StructurallyEquivalent(CanonicalOperationArguments),
}

impl OperationAuthorizationArgumentMatch {
    /// Return whether `actual` canonicalized arguments satisfy this matching rule.
    pub fn matches(&self, actual: Option<&CanonicalOperationArguments>) -> bool {
        match self {
            Self::AnyArguments => true,
            Self::StructurallyEquivalent(expected) => {
                actual.is_some_and(|candidate| candidate == expected)
            }
        }
    }
}

cloud_terrastodon_registry::register_thing!(OperationAuthorizationArgumentMatch);

#[cfg(test)]
mod tests {
    use super::OperationAuthorizationArgumentMatch;
    use crate::CanonicalOperationArguments;
    use facet_value::value;

    #[test]
    fn matches_any_or_structurally_equivalent_arguments() {
        let first = CanonicalOperationArguments {
            value: value!({ "name": "alpha", "count": 2 }),
        };
        let equivalent = CanonicalOperationArguments {
            value: value!({ "name": "alpha", "count": 2 }),
        };
        let different = CanonicalOperationArguments {
            value: value!({ "name": "beta", "count": 2 }),
        };

        assert!(OperationAuthorizationArgumentMatch::AnyArguments.matches(None));
        assert!(OperationAuthorizationArgumentMatch::AnyArguments.matches(Some(&first)));

        let exact = OperationAuthorizationArgumentMatch::StructurallyEquivalent(first);
        assert!(exact.matches(Some(&equivalent)));
        assert!(!exact.matches(Some(&different)));
        assert!(!exact.matches(None));
    }
}
