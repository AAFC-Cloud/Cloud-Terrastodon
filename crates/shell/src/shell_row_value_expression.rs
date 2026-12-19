use crate::shell_pipeline_shape::ShellPipelineShape;
use crate::shell_row_operator::ShellRowOperator;
use crate::shell_row_reference::ShellRowReference;
use crate::shell_row_scope::ShellRowScope;
use crate::shell_row_scope::ShellRowShapeScope;
use crate::shell_token_stream::ShellTokenStream;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use eyre::bail;
use eyre::eyre;
use facet_value::Value;

/// A pure expression evaluated against the current pipeline row.
pub(crate) enum ShellRowValueExpression {
    Reference(ShellRowReference),
    Literal(Value),
    Binary {
        left: Box<Self>,
        operator: ShellRowOperator,
        right: Box<Self>,
    },
    /// Missing fields are false when a reference is tested on its own.
    TestReference(ShellRowReference),
    HasKey {
        container: ShellRowReference,
        key: String,
    },
    All(Vec<Self>),
    Json(Box<Self>),
}

impl ShellRowValueExpression {
    /// Return `None` for input that belongs to the nested shell-command parser.
    pub(crate) fn parse(input: &str) -> Result<Option<Self>> {
        let input = input.trim();
        let (input, json) = match input
            .strip_suffix(" as json")
            .or_else(|| input.strip_suffix(" to json"))
            .or_else(|| input.strip_suffix(" into json"))
        {
            Some(input) => (input.trim_end(), true),
            None => (input, false),
        };
        let expression = if let Some(atom) = Self::atom(input) {
            atom
        } else if let Some(binary) = Self::binary(input, Self::atom)? {
            binary
        } else if ShellRowReference::starts_reference(input)
            || input.starts_with(['"', '[', '{'])
            || input.starts_with(|character: char| character.is_ascii_digit())
        {
            bail!(
                "expected a row reference, a JSON value, or a comparison or addition with two operands"
            );
        } else {
            return Ok(None);
        };
        Ok(Some(if json {
            Self::Json(Box::new(expression))
        } else {
            expression
        }))
    }

    pub(crate) fn parse_predicate(input: &str) -> Result<Option<Self>> {
        let parts = ShellTokenStream::split_top_level(input, &[','])?;
        let comma_separated = parts.len() > 1;
        let mut conditions = Vec::new();
        for part in parts {
            let parts = ShellTokenStream::split_top_level(part, &['&'])?;
            let [first, rest @ ..] = parts.as_slice() else {
                bail!("expected a row predicate");
            };
            let conjunction = !rest.is_empty() || comma_separated;
            let first = Self::predicate_clause(first)?;
            if !conjunction {
                return Ok(first);
            }
            let first = first.ok_or_else(|| eyre!("expected a predicate before ',' or '&&'"))?;
            conditions.push(first);
            for pair in rest.chunks(2) {
                let ["", condition] = pair else {
                    bail!("use '&&' to join row predicates");
                };
                conditions.push(
                    Self::predicate_clause(condition)?
                        .ok_or_else(|| eyre!("expected a row predicate after '&&'"))?,
                );
            }
        }
        Ok(Some(Self::All(conditions)))
    }

    fn predicate_clause(input: &str) -> Result<Option<Self>> {
        let input = input.trim();
        if let Some(atom) = Self::predicate_atom(input) {
            return Ok(Some(match atom {
                Self::Reference(reference) => Self::TestReference(reference),
                atom => atom,
            }));
        }
        if let Some((left, right)) = input.split_once(char::is_whitespace)
            && let Some(Self::Reference(container)) = Self::predicate_atom(left)
            && let Some(key) = right
                .trim_start()
                .strip_prefix("has")
                .and_then(|tail| tail.strip_prefix(char::is_whitespace))
                .and_then(|tail| tail.trim_start().strip_prefix("key"))
                .and_then(|tail| tail.strip_prefix(char::is_whitespace))
        {
            let key = facet_json::from_str(key.trim())
                .map_err(|_| eyre!("expected a quoted key name after 'has key'"))?;
            return Ok(Some(Self::HasKey { container, key }));
        }
        Self::binary(input, Self::predicate_atom)
    }

    fn predicate_atom(input: &str) -> Option<Self> {
        Self::atom(input)
            .or_else(|| ShellRowReference::from_implicit_field(input.trim()).map(Self::Reference))
    }

    fn binary(input: &str, atom: fn(&str) -> Option<Self>) -> Result<Option<Self>> {
        let parts = ShellTokenStream::split_top_level(input, ShellRowOperator::DELIMITERS)?;
        let [left, _, ..] = parts.as_slice() else {
            return Ok(None);
        };
        let Some(left_atom) = atom(left) else {
            return Ok(None);
        };
        let (operator, right) = ShellRowOperator::parse_prefix(&input[left.len()..])
            .ok_or_else(|| eyre!("expected a row operator such as ==, >=, or +"))?;
        let right = atom(right)
            .ok_or_else(|| eyre!("expected one row reference or JSON value after the operator"))?;
        Ok(Some(Self::Binary {
            left: Box::new(left_atom),
            operator,
            right: Box::new(right),
        }))
    }

    fn atom(input: &str) -> Option<Self> {
        let input = input.trim();
        if let Some(reference) = ShellRowReference::from_atom(input) {
            return Some(Self::Reference(reference));
        }
        facet_json::from_str(input).ok().map(Self::Literal)
    }

    pub(crate) fn static_shape(
        &self,
        scope: ShellRowShapeScope<'_>,
    ) -> Result<Option<ShellPipelineShape>> {
        match self {
            Self::Reference(reference) => Ok(reference
                .static_shape(scope)?
                .map(ShellPipelineShape::Serialized)),
            Self::Literal(_)
            | Self::Binary { .. }
            | Self::TestReference(_)
            | Self::HasKey { .. }
            | Self::All(_)
            | Self::Json(_) => Ok(None),
        }
    }

    pub(crate) fn validate_required_references(&self, scope: ShellRowShapeScope<'_>) -> Result<()> {
        match self {
            Self::Reference(reference) => {
                reference.static_shape(scope)?;
            }
            Self::Binary { left, right, .. } => {
                left.validate_required_references(scope)?;
                right.validate_required_references(scope)?;
            }
            Self::All(conditions) => {
                for condition in conditions {
                    condition.validate_required_references(scope)?;
                }
            }
            Self::Json(expression) => expression.validate_required_references(scope)?,
            Self::Literal(_) | Self::TestReference(_) | Self::HasKey { .. } => (),
        }
        Ok(())
    }

    pub(crate) fn evaluate(&self, scope: ShellRowScope<'_>) -> Result<Value> {
        match self {
            Self::Reference(reference) => reference.resolve(scope).cloned(),
            Self::Literal(value) => Ok(value.clone()),
            Self::Binary {
                left,
                operator,
                right,
            } => operator.evaluate(left.evaluate(scope)?, right.evaluate(scope)?),
            Self::TestReference(reference) => Ok(Value::from(
                reference.resolve_optional(scope)?.is_some_and(Self::truthy),
            )),
            Self::HasKey { container, key } => Ok(Value::from(
                container
                    .resolve_optional(scope)?
                    .and_then(Value::as_object)
                    .is_some_and(|object| object.get(key.as_str()).is_some()),
            )),
            Self::All(conditions) => {
                for condition in conditions {
                    if !Self::truthy(&condition.evaluate(scope)?) {
                        return Ok(Value::from(false));
                    }
                }
                Ok(Value::from(true))
            }
            Self::Json(expression) => Ok(Value::from(facet_json::to_string(
                &expression.evaluate(scope)?,
            )?)),
        }
    }

    pub(crate) fn truthy(value: &Value) -> bool {
        if let Some(boolean) = value.as_bool() {
            boolean
        } else if let Some(number) = value.as_number() {
            number.to_f64_lossy() != 0.0
        } else if let Some(text) = value.as_string() {
            !text.as_str().is_empty()
        } else if let Some(array) = value.as_array() {
            !array.is_empty()
        } else {
            !value.is_null()
        }
    }

    /// Keep the reflected source attached when a row field feeds a child pipeline.
    pub(crate) fn evaluate_input(&self, scope: ShellRowScope<'_>) -> Result<CliOutput> {
        if let Self::Reference(reference) = self
            && let Some(view) = reference.view(scope)?
        {
            return Ok(view);
        }
        Ok(CliOutput::facet(self.evaluate(scope)?).with_provenance(scope.provenance()))
    }

    pub(crate) fn lookup<'row, 'path>(
        row: &'row Value,
        path: impl IntoIterator<Item = &'path str>,
    ) -> Result<&'row Value> {
        path.into_iter().try_fold(row, |value, key| {
            Self::member(value, key).ok_or_else(|| eyre!("row has no field or item {key:?}"))
        })
    }

    pub(crate) fn member<'value>(value: &'value Value, key: &str) -> Option<&'value Value> {
        if let Some(object) = value.as_object() {
            object.get(key)
        } else {
            value.as_array()?.get(key.parse::<usize>().ok()?)
        }
    }

    /// Render one existing scalar as data for a nested command argument.
    pub(crate) fn scalar_argument(value: &Value) -> Result<String> {
        if let Some(text) = value.as_string() {
            Ok(text.as_str().to_owned())
        } else if value.is_number() || value.as_bool().is_some() {
            Ok(facet_json::to_string(value)?)
        } else {
            bail!(
                "a row command argument must be text, a number, or a boolean; select a scalar field"
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn row_expressions_keep_typed_fields_and_ignore_operators_in_literals() -> Result<()> {
        let row: Value = facet_json::from_str(r#"{"group":{"name":"A+B > 0","count":3}}"#)?;
        let scope = ShellRowScope::dynamic(&row, &row, None);
        for (input, expected) in [
            ("$_.group.count + 1", Value::from(4)),
            ("$_.group.count >= 3", Value::from(true)),
            (r#"$_.group.name == "A+B > 0""#, Value::from(true)),
            ("$_.group.count as json", Value::from("3")),
            ("$_.group.count to json", Value::from("3")),
            ("$_.group.count into json", Value::from("3")),
        ] {
            assert_eq!(
                ShellRowValueExpression::parse(input)?
                    .unwrap()
                    .evaluate(scope)?,
                expected
            );
        }
        let current = Value::from(4);
        assert_eq!(
            ShellRowValueExpression::parse("$0.group.count + $_")?
                .unwrap()
                .evaluate(ShellRowScope::dynamic(&current, &current, Some(&scope)))?,
            Value::from(7),
        );
        assert!(ShellRowValueExpression::parse("az ad group show --group-id=$_")?.is_none());
        assert!(ShellRowValueExpression::parse("$*")?.is_none());
        assert!(ShellRowValueExpression::parse("$_.group.count >").is_err());
        let list = facet_json::from_str("[42]")?;
        assert_eq!(
            ShellRowValueExpression::parse("$_.0")?
                .unwrap()
                .evaluate(ShellRowScope::dynamic(&list, &list, None))?,
            Value::from(42),
        );
        let max = Value::from(i128::MAX);
        assert!(
            ShellRowValueExpression::parse("$_ + 1")?
                .unwrap()
                .evaluate(ShellRowScope::dynamic(&max, &max, None))
                .is_err()
        );
        Ok(())
    }
}
