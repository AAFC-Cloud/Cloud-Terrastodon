use crate::RuleEvaluationContext;
use cloud_terrastodon_auth_types::AuthSource;
use cloud_terrastodon_execution::ExecutionOrigin;
use eyre::Result;
use eyre::bail;
use eyre::ensure;
use facet_value::Value;

/// Unquoted operands whose meaning is determined by the request field.
/// Explicit JSON literals retain structural equality for existing rules.
pub(crate) enum RuleOperand {
    Origin(ExecutionOrigin),
    Authentication(AuthSource),
    Unset,
}

impl RuleOperand {
    pub(crate) fn parse(path: &[&str], source: &str) -> Result<Option<Self>> {
        if source == "unset" {
            return Ok(Some(Self::Unset));
        }
        if !source.starts_with(char::is_alphabetic) || matches!(source, "null" | "true" | "false") {
            return Ok(None);
        }
        let (qualifier, name) = source
            .rsplit_once("::")
            .map_or((None, source), |(ty, name)| (Some(ty), name));
        match path {
            ["origin"] => {
                ensure!(
                    qualifier.is_none_or(|ty| ty == "ExecutionOrigin"),
                    "Expected an ExecutionOrigin, got {source}"
                );
                let origin = if name.eq_ignore_ascii_case("Agent") {
                    ExecutionOrigin::Agent
                } else if name.eq_ignore_ascii_case("User") {
                    ExecutionOrigin::User
                } else {
                    bail!(
                        "Unknown ExecutionOrigin {source:?}. Use ExecutionOrigin::Agent or ExecutionOrigin::User"
                    );
                };
                Ok(Some(Self::Origin(origin)))
            }
            ["arguments" | "canonical_arguments", "auth_source"]
            | ["canonical_arguments", "value", "auth_source"] => {
                ensure!(
                    qualifier.is_none_or(|ty| ty == "AuthSource"),
                    "Expected an AuthSource, got {source}"
                );
                let source = match name {
                    "PersonalAccessToken" => AuthSource::PersonalAccessToken,
                    "AzureCli" => AuthSource::AzureCli,
                    "WorkloadIdentity" => AuthSource::WorkloadIdentity,
                    _ => name.parse()?,
                };
                Ok(Some(Self::Authentication(source)))
            }
            _ => Ok(None),
        }
    }

    pub(crate) fn matches(&self, request: &RuleEvaluationContext, path: &[&str]) -> Result<bool> {
        Ok(match self {
            Self::Origin(expected) => request.request.origin == *expected,
            Self::Authentication(expected) => {
                // Canonical command arguments are dynamic Facet values. Only a
                // known, explicit selection may satisfy an authentication check.
                let actual = request.resolve(path)?;
                actual
                    .as_ref()
                    .and_then(Value::as_string)
                    .is_some_and(|value| {
                        value
                            .as_str()
                            .parse::<AuthSource>()
                            .is_ok_and(|actual| actual == *expected)
                    })
            }
            Self::Unset => request.resolve(path)?.is_none_or(|actual| actual.is_null()),
        })
    }
}
