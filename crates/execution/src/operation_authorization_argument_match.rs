use crate::CallerPrincipal;
use crate::CanonicalOperationArguments;
use crate::OperationAuthorizationDecisionRequest;
use crate::PipelineInputAuthorization;
use facet::Facet;
use facet_value::Value;

/// Rule describing how an authorization permit matches an operation's
/// canonicalized arguments.
#[derive(Debug, Clone, PartialEq, Eq, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum OperationAuthorizationArgumentMatch {
    /// Permit applies regardless of the invocation's concrete arguments.
    AnyArguments,
    /// Each named path must be present and equal, including an explicit null.
    /// Nested keys are segments, never a prefix or substring comparison.
    Fields(std::collections::BTreeMap<crate::FieldProvenancePath, Value>),
    CallerRelative {
        reviewed: CanonicalOperationArguments,
        caller_bound_fields: Vec<String>,
    },
    /// Explicit metadata keeps literal digest strings distinct from hashed arguments.
    Redacted {
        matcher: Box<Self>,
        fields: Vec<String>,
    },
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
    pub(crate) fn is_empty_selection(&self) -> bool {
        match self {
            Self::Fields(fields) => fields.is_empty(),
            Self::ExceptFields { fields, .. }
            | Self::CallerRelative {
                caller_bound_fields: fields,
                ..
            } => fields.is_empty(),
            Self::StringField { field, .. } => field.trim().is_empty(),
            Self::Redacted { matcher, .. } => matcher.is_empty_selection(),
            _ => false,
        }
    }
    /// Pin the selected, present fields to their typed values. A path through a
    /// missing key cannot turn an empty selection into an unrestricted permit.
    pub fn selected_fields(
        request: &OperationAuthorizationDecisionRequest,
        fields: &[String],
    ) -> eyre::Result<Self> {
        eyre::ensure!(
            !fields.is_empty() && !request.has_hidden_inputs(),
            "Choose at least one visible field"
        );
        let args = request
            .canonical_arguments
            .as_ref()
            .ok_or_else(|| eyre::eyre!("Arguments are pending"))?;
        let mut selected = std::collections::BTreeMap::new();
        for name in fields {
            let path = crate::FieldProvenancePath::parse(name)?;
            let value =
                Self::at_path(args, &path).ok_or_else(|| eyre::eyre!("Unknown field {name}"))?;
            selected.insert(path, value.clone());
        }
        Ok(Self::Fields(selected))
    }

    fn at_path<'a>(
        args: &'a CanonicalOperationArguments,
        path: &crate::FieldProvenancePath,
    ) -> Option<&'a Value> {
        path.segments().try_fold(&args.value, |value, segment| {
            value.as_object()?.get(segment)
        })
    }

    fn hashed(
        args: &CanonicalOperationArguments,
        fields: &[String],
    ) -> eyre::Result<CanonicalOperationArguments> {
        let mut result = args.clone();
        let object = result
            .value
            .as_object_mut()
            .ok_or_else(|| eyre::eyre!("Hidden arguments require named fields"))?;
        for field in fields {
            let value = object
                .get(field.as_str())
                .ok_or_else(|| eyre::eyre!("Missing hidden argument"))?;
            let digest = PipelineInputAuthorization::compute_value_digest(value);
            eyre::ensure!(!digest.is_empty(), "Cannot encode hidden argument");
            object.insert(field.as_str(), Value::from(digest));
        }
        Ok(result)
    }
    pub(crate) fn redacted_for_request(
        &self,
        request: &OperationAuthorizationDecisionRequest,
    ) -> eyre::Result<Self> {
        let mut fields: Vec<_> = request
            .argument_provenance
            .iter()
            .filter(|(_, p)| p.has_hidden_content())
            .filter_map(|(path, _)| path.segments().next().map(str::to_owned))
            .collect();
        if let Some(input) = &request.pipeline_input
            && input.provenance.has_hidden_content()
            && let Some(name) = &input.bound_field
        {
            fields.push(name.clone());
        }
        fields.sort();
        fields.dedup();
        if fields.is_empty() || matches!(self, Self::AnyArguments) {
            return Ok(self.clone());
        }
        let mut matcher = self.clone();
        let reviewed = match &mut matcher {
            Self::StructurallyEquivalent(r)
            | Self::ExceptFields { reviewed: r, .. }
            | Self::CallerRelative { reviewed: r, .. } => r,
            Self::StringField {
                reviewed, field, ..
            } if !fields.contains(field) => reviewed,
            Self::StringField { reviewed, .. } => {
                return Self::StructurallyEquivalent(reviewed.clone())
                    .redacted_for_request(request);
            }
            Self::Fields(_) => {
                // Hidden fields may occur inside a selected subtree. Pin the reviewed value
                // before hashing. The redacted matcher cannot widen a partial approval.
                return Self::StructurallyEquivalent(
                    request
                        .canonical_arguments
                        .clone()
                        .ok_or_else(|| eyre::eyre!("Missing canonical arguments"))?,
                )
                .redacted_for_request(request);
            }
            _ => {
                eyre::bail!("Cannot redact an already encoded argument match");
            }
        };
        *reviewed = Self::hashed(reviewed, &fields)?;
        Ok(Self::Redacted {
            matcher: Box::new(matcher),
            fields,
        })
    }
    fn scalar_text(value: &facet_value::Value) -> Option<&str> {
        let text = match value.as_array() {
            Some(values) if values.len() == 1 => values.get(0)?,
            Some(_) => return None,
            None => value,
        };
        Some(text.as_string()?.as_str())
    }

    /// Return whether `actual` canonicalized arguments satisfy this matching rule.
    pub fn matches(&self, request: &OperationAuthorizationDecisionRequest) -> bool {
        self.check(
            request.canonical_arguments.as_ref(),
            Some(&request.effective_caller()),
        )
    }
    /// Argument-only shell predicates cannot authenticate a caller.
    pub fn matches_arguments(&self, actual: Option<&CanonicalOperationArguments>) -> bool {
        self.check(actual, None)
    }
    fn check(
        &self,
        actual: Option<&CanonicalOperationArguments>,
        caller: Option<&CallerPrincipal>,
    ) -> bool {
        match self {
            Self::AnyArguments => true,
            Self::Fields(fields) => {
                !fields.is_empty()
                    && actual.is_some_and(|args| {
                        fields
                            .iter()
                            .all(|(path, expected)| Self::at_path(args, path) == Some(expected))
                    })
            }
            Self::Redacted { matcher, fields } => actual.is_some_and(|args| {
                Self::hashed(args, fields).is_ok_and(|hashed| matcher.check(Some(&hashed), caller))
            }),
            Self::CallerRelative {
                reviewed,
                caller_bound_fields,
            } => {
                let (Some(expected), Some(actual), Some(caller)) = (
                    reviewed.value.as_object(),
                    actual.and_then(|a| a.value.as_object()),
                    caller,
                ) else {
                    return false;
                };
                !caller_bound_fields.is_empty()
                    && expected.len() == actual.len()
                    && caller_bound_fields.iter().all(|field| {
                        let id = match field.as_str() {
                            "chat_id" => caller.chat_id(),
                            "notebook_id" => caller.notebook_id(),
                            "cell_id" => caller.cell_id(),
                            _ => None,
                        };
                        id.is_some_and(|id| {
                            !id.is_empty()
                                && actual.get(field.as_str()).and_then(Self::scalar_text)
                                    == Some(id)
                        })
                    })
                    && expected.iter().all(|(key, v)| {
                        actual.get(key.as_str()).is_some_and(|other| {
                            other == v || caller_bound_fields.iter().any(|f| f == key.as_str())
                        })
                    })
            }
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
        let check = |v| guard.matches_arguments(Some(&CanonicalOperationArguments::new(v)));
        assert!(check(value!({"org":"a","id":2,"name":"y"})));
        assert!(!check(value!({"org":"b","id":2,"name":"y"})));
        assert!(!check(value!({"org":"a","id":2})));
        assert!(!check(value!({"org":"a","id":2,"other":"y"})));
        assert!(!check(value!({"org":"a","id":2,"name":"y","other":true})));
        assert!(!guard.matches_arguments(None));
    }

    #[test]
    fn varying_a_single_text_argument_preserves_the_rest_of_the_contract() {
        let args = |value| CanonicalOperationArguments::new(value);
        let guard = OperationAuthorizationArgumentMatch::StringField {
            reviewed: args(value!({"text":["hello"],"backend":["windows"]})),
            field: "text".into(),
            prefix: "hello".into(),
        };
        assert!(guard.matches_arguments(Some(&args(
            value!({"text":["hello again"],"backend":["windows"]})
        ))));
        for bad in [
            value!({"text":["goodbye"],"backend":["windows"]}),
            value!({"text":["hello"],"backend":["different"]}),
            value!({"text":["hello","goodbye"],"backend":["windows"]}),
            value!({"text":["hello"],"backend":["windows"],"file":["file"]}),
            value!({"text":"hello","backend":["windows"]}),
        ] {
            assert!(!guard.matches_arguments(Some(&args(bad))));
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

        assert!(OperationAuthorizationArgumentMatch::AnyArguments.matches_arguments(None));
        assert!(OperationAuthorizationArgumentMatch::AnyArguments.matches_arguments(Some(&first)));

        let exact = OperationAuthorizationArgumentMatch::StructurallyEquivalent(first);
        assert!(exact.matches_arguments(Some(&equivalent)));
        assert!(!exact.matches_arguments(Some(&different)));
        assert!(!exact.matches_arguments(None));
    }
}
