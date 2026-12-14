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
    /// All fields except one reviewed text field must match exactly. CTMP
    /// uses singleton arrays for scalar CLI arguments, preserving repeats.
    StringField {
        reviewed: CanonicalOperationArguments,
        field: String,
        prefix: String,
    },
    /// Only the explicitly reviewed fields can vary. The key set stays fixed.
    ExceptFields {
        reviewed: CanonicalOperationArguments,
        fields: Vec<String>,
    },
}

impl OperationAuthorizationArgumentMatch {
    fn scalar_text(value: &facet_value::Value) -> Option<&str> {
        let text = match value.as_array() {
            Some(values) if values.len() == 1 => values.get(0)?,
            Some(_) => return None,
            None => value,
        };
        Some(text.as_string()?.as_str())
    }

    /// Return whether `actual` canonicalized arguments satisfy this matching rule.
    pub fn matches(&self, actual: Option<&CanonicalOperationArguments>) -> bool {
        match self {
            Self::AnyArguments => true,
            Self::ExceptFields { reviewed, fields } => {
                let Some(expected) = reviewed.value.as_object() else {
                    return false;
                };
                let Some(actual) = actual.and_then(|args| args.value.as_object()) else {
                    return false;
                };
                !fields.is_empty()
                    && fields
                        .iter()
                        .all(|name| expected.get(name.as_str()).is_some())
                    && expected.len() == actual.len()
                    && expected.iter().all(|(name, value)| {
                        actual.get(name.as_str()).is_some_and(|candidate| {
                            candidate == value || fields.iter().any(|field| field == name.as_str())
                        })
                    })
            }
            Self::StringField {
                reviewed,
                field,
                prefix,
            } => {
                let Some(expected) = reviewed.value.as_object() else {
                    return false;
                };
                let Some(actual) = actual.and_then(|args| args.value.as_object()) else {
                    return false;
                };
                let Some(previous) = expected.get(field.as_str()) else {
                    return false;
                };
                let Some(candidate) = actual.get(field.as_str()) else {
                    return false;
                };
                if expected.len() != actual.len()
                    || field.is_empty()
                    || previous.as_array().is_some() != candidate.as_array().is_some()
                    || Self::scalar_text(previous).is_none()
                    || !Self::scalar_text(candidate)
                        .is_some_and(|text| text.starts_with(prefix.as_str()))
                {
                    return false;
                }
                expected.iter().all(|(key, value)| {
                    key.as_str() == field.as_str() || actual.get(key.as_str()) == Some(value)
                })
            }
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
    fn varying_fields_requires_all_other_values_and_the_same_keys() {
        let guard = OperationAuthorizationArgumentMatch::ExceptFields {
            reviewed: CanonicalOperationArguments::new(value!({"org":"a","id":1,"name":"x"})),
            fields: vec!["id".into(), "name".into()],
        };
        let check = |v| guard.matches(Some(&CanonicalOperationArguments::new(v)));
        assert!(check(value!({"org":"a","id":2,"name":"y"})));
        assert!(!check(value!({"org":"b","id":2,"name":"y"})));
        assert!(!check(value!({"org":"a","id":2})));
        assert!(!check(value!({"org":"a","id":2,"other":"y"})));
        assert!(!check(value!({"org":"a","id":2,"name":"y","other":true})));
        assert!(!guard.matches(None));
    }

    #[test]
    fn varying_a_single_text_argument_preserves_the_rest_of_the_contract() {
        let args = |value| CanonicalOperationArguments::new(value);
        let guard = OperationAuthorizationArgumentMatch::StringField {
            reviewed: args(value!({"text":["hello"],"backend":["windows"]})),
            field: "text".into(),
            prefix: "hello".into(),
        };
        assert!(guard.matches(Some(&args(
            value!({"text":["hello again"],"backend":["windows"]})
        ))));
        for bad in [
            value!({"text":["goodbye"],"backend":["windows"]}),
            value!({"text":["hello"],"backend":["different"]}),
            value!({"text":["hello","goodbye"],"backend":["windows"]}),
            value!({"text":["hello"],"backend":["windows"],"file":["file"]}),
            value!({"text":"hello","backend":["windows"]}),
        ] {
            assert!(!guard.matches(Some(&args(bad))));
        }
    }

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
