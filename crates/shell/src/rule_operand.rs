use crate::RuleEvaluationContext;
use crate::rule_request_path::RuleRequestPath;
use crate::shell_selector::ShellSelector::Field;
use crate::shell_token_stream::ShellTokenStream;
use cloud_terrastodon_auth_types::AuthSource;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use facet::Type;
use facet::UserType;
use facet_value::Value;

/// Unquoted operands whose meaning is determined by the request field.
/// Explicit JSON literals retain structural equality for existing rules.
pub(crate) enum RuleOperand {
    Variant {
        name: &'static str,
        effective_name: &'static str,
    },
    Authentication(AuthSource),
    Operation(String),
    Unset,
}

impl RuleOperand {
    /// Only emit plain paths. Other operation names need JSON and shell escaping.
    pub(crate) fn is_operation_path(source: &str) -> bool {
        source.contains("::")
            && source.split("::").all(|part| {
                let mut chars = part.chars();
                chars
                    .next()
                    .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
                    && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
            })
    }

    pub(crate) fn operation_argument(operation: &str) -> Result<String> {
        if Self::is_operation_path(operation) {
            return Ok(operation.to_owned());
        }
        Ok(ShellTokenStream::quote_argument(&facet_json::to_string(
            &operation,
        )?))
    }

    pub(crate) fn parse(path: &RuleRequestPath<'_>, source: &str) -> Result<Option<Self>> {
        if let RuleRequestPath::Request(steps) = path
            && matches!(steps.as_slice(), [Field("operation")])
            && Self::is_operation_path(source)
        {
            return Ok(Some(Self::Operation(source.to_owned())));
        }
        if source == "unset" {
            return Ok(Some(Self::Unset));
        }
        if !source.starts_with(char::is_alphabetic) || matches!(source, "null" | "true" | "false") {
            return Ok(None);
        }
        let (qualifier, name) = source
            .rsplit_once("::")
            .map_or((None, source), |(ty, name)| (Some(ty), name));
        let shape = path.shape()?;
        if let Type::User(UserType::Enum(enumeration)) = shape.ty
            && !shape.has_any_proxy()
        {
            ensure!(
                qualifier.is_none_or(|ty| ty == shape.type_identifier),
                "Expected {}, got {source}",
                shape.type_identifier
            );
            let variant = enumeration
                .variants
                .iter()
                .find(|variant| {
                    variant.name.eq_ignore_ascii_case(name)
                        || variant.effective_name().eq_ignore_ascii_case(name)
                })
                .ok_or_else(|| eyre!("Unknown variant {source:?} on {shape}"))?;
            return Ok(Some(Self::Variant {
                name: variant.name,
                effective_name: variant.effective_name(),
            }));
        }
        // The command argument bag is dynamic. Keep the CLI vocabulary for
        // authentication sources, including aliases such as PAT and azure-cli.
        if let RuleRequestPath::Request(steps) = path
            && matches!(
                steps.as_slice(),
                [
                    Field("canonical_arguments"),
                    Field("value"),
                    Field("auth_source")
                ]
            )
        {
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
            return Ok(Some(Self::Authentication(source)));
        }
        Ok(None)
    }

    pub(crate) fn matches(
        &self,
        request: &RuleEvaluationContext,
        path: &RuleRequestPath<'_>,
    ) -> Result<bool> {
        Ok(match self {
            Self::Operation(expected) => request.request.operation() == expected,
            Self::Variant {
                name,
                effective_name,
            } => path.resolve_variant_name(request)?.is_some_and(
                |(actual_name, actual_effective)| {
                    actual_name == *name || actual_effective == *effective_name
                },
            ),
            Self::Authentication(expected) => {
                // Canonical command arguments are dynamic Facet values. Only a
                // known, explicit selection may satisfy an authentication check.
                let actual = path.resolve(request)?;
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
            Self::Unset => path.resolve(request)?.is_none_or(|actual| actual.is_null()),
        })
    }
}
