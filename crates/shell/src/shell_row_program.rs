use crate::AgentApprovalStore;
use crate::ShellMappedEntry;
use crate::ShellVariables;
use crate::shell_pipeline_shape::ShellPipelineShape;
use crate::shell_row_expression::ShellRowExpression;
use crate::shell_row_operation::ShellRowOperation;
use crate::shell_row_scope::ShellRowScope;
use crate::shell_row_scope::ShellRowShapeScope;
use crate::shell_token_stream::ShellTokenStream;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_execution::ValueProvenance;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use facet::Facet;
use facet_value::VObject;
use facet_value::Value;
use std::collections::HashSet;
use std::str::FromStr;

/// A row expression or an explicit record built from named row expressions.
pub(crate) enum ShellRowProgram {
    Expression(ShellRowExpression),
    Record(Vec<(String, ShellRowExpression)>),
}

impl FromStr for ShellRowProgram {
    type Err = eyre::Report;

    fn from_str(source: &str) -> Result<Self> {
        let entries = ShellTokenStream::split_top_level(source, &[','])?;
        if let Some(first) = entries.first()
            && Self::assignment(first).is_some()
        {
            let mut seen = HashSet::new();
            let fields = entries
                .iter()
                .map(|entry| {
                    let (name, expression) = Self::assignment(entry).ok_or_else(|| {
                        eyre::eyre!("expected name = expression or name: expression in {entry:?}")
                    })?;
                    ensure!(seen.insert(name), "duplicate row field {name:?}");
                    Ok((name.to_owned(), ShellRowExpression::parse(expression)?))
                })
                .collect::<Result<_>>()?;
            Ok(Self::Record(fields))
        } else {
            Ok(Self::Expression(ShellRowExpression::parse(source)?))
        }
    }
}

impl ShellRowProgram {
    pub fn from_arguments(arguments: &[String]) -> Result<Self> {
        if let [source] = arguments
            && let Some(body) = source
                .strip_prefix('{')
                .and_then(|source| source.strip_suffix('}'))
        {
            return body.parse();
        }
        arguments.join(" ").parse()
    }

    fn assignment(source: &str) -> Option<(&str, &str)> {
        let (name, value) = source.split_once(['=', ':'])?;
        let name = name.trim();
        let mut chars = name.chars();
        let first = chars.next()?;
        if !(first.is_ascii_alphabetic() || first == '_')
            || value.starts_with('=')
            || !chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
        {
            return None;
        }
        Some((name, value.trim()))
    }

    pub fn admit(&self, executor: &CloudTerrastodonExecutor) -> Result<bool> {
        let uses_commands = match self {
            Self::Expression(expression) => expression.uses_commands(),
            Self::Record(fields) => fields
                .iter()
                .any(|(_, expression)| expression.uses_commands()),
        };
        ensure!(
            !uses_commands || executor.origin() != ExecutionOrigin::Agent,
            "row blocks that invoke commands require a human shell session"
        );
        Ok(uses_commands)
    }

    pub(crate) fn static_mapped_shape(
        &self,
        input: &ShellPipelineShape,
        parent: Option<&ShellRowShapeScope<'_>>,
        operation: ShellRowOperation,
    ) -> Result<Option<ShellPipelineShape>> {
        let Some((input_shape, current, list)) = input.row_input() else {
            return Ok(None);
        };
        let Self::Expression(expression) = self else {
            return Ok(None);
        };
        if matches!(operation, ShellRowOperation::MapValues { .. }) {
            if !list || !current.is_type::<ShellMappedEntry>() {
                return Ok(None);
            }
            let scope = ShellRowScope::new(input_shape, Some(Value::SHAPE), parent);
            return Ok(expression
                .static_shape(scope)?
                .map(|_| ShellPipelineShape::reflected(Vec::<ShellMappedEntry>::SHAPE)));
        }
        let shape =
            expression.static_shape(ShellRowScope::new(input_shape, Some(current), parent))?;
        if matches!(operation, ShellRowOperation::Associate { .. }) && list {
            return Ok(shape.and_then(|shape| {
                Some(ShellPipelineShape::Projection {
                    fields: vec![
                        ("key".to_owned(), current),
                        ("value".to_owned(), shape.source_shape()?),
                    ],
                    list: true,
                })
            }));
        }
        Ok(if list {
            shape
                .and_then(|shape| shape.source_shape())
                .map(ShellPipelineShape::List)
        } else {
            shape
        })
    }

    pub async fn evaluate(
        &self,
        scope: ShellRowScope<'_>,
        executor: &CloudTerrastodonExecutor,
        variables: Option<&ShellVariables>,
        rule_store: Option<&AgentApprovalStore>,
        read_only: bool,
    ) -> Result<(Value, ValueProvenance)> {
        match self {
            Self::Expression(expression) => {
                expression
                    .evaluate(scope, executor, variables, rule_store, read_only)
                    .await
            }
            Self::Record(fields) => {
                let mut provenance = scope.provenance();
                let mut object = VObject::new();
                for (name, expression) in fields {
                    executor.cancellation().bail_if_cancelled()?;
                    let (value, child) = expression
                        .evaluate(scope, executor, variables, rule_store, read_only)
                        .await
                        .wrap_err_with(|| format!("evaluating {name}"))?;
                    provenance = provenance.join(&child);
                    object.insert(name.as_str(), value);
                }
                Ok((Value::from(object), provenance))
            }
        }
    }

    pub async fn evaluate_output(
        &self,
        scope: ShellRowScope<'_>,
        executor: &CloudTerrastodonExecutor,
        variables: Option<&ShellVariables>,
        rule_store: Option<&AgentApprovalStore>,
        read_only: bool,
    ) -> Result<CliOutput> {
        match self {
            Self::Expression(expression) => {
                expression
                    .evaluate_output(scope, executor, variables, rule_store, read_only)
                    .await
            }
            Self::Record(_) => {
                let (value, p) = self
                    .evaluate(scope, executor, variables, rule_store, read_only)
                    .await?;
                Ok(CliOutput::facet(value).with_provenance(p))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ShellEntraGroupSelection;
    use cloud_terrastodon_azure::EntraDirectoryObject;
    use cloud_terrastodon_azure::EntraGroup;
    use std::sync::Arc;

    #[test]
    fn nested_map_uses_the_current_group_and_original_tenant_to_describe_the_output() -> Result<()>
    {
        let selection =
            ShellPipelineShape::reflected(ShellEntraGroupSelection::<EntraGroup>::SHAPE);
        for source in [
            "$0.groups | select { az ad group member list --group-id $_.id --tenant $0.tenant_id }",
            "$1.groups | select { az ad group member list --group-id $3.id --tenant $0.tenant_id }",
            "$1.groups | select { az ad group member list --group-id $2.0.id --tenant $0.tenant_id }",
        ] {
            let program: ShellRowProgram = source.parse()?;
            assert!(
                matches!(
                    program.static_mapped_shape(&selection, None, ShellRowOperation::Map)?,
                    Some(ShellPipelineShape::List(shape)) if shape.is_shape(Vec::<Arc<EntraDirectoryObject>>::SHAPE)
                ),
                "{source}"
            );
        }

        let bad_binding: ShellRowProgram = "$0.groups | % { az ad group member list --group-id $_.wrong_field --tenant $0.tenant_id }".parse()?;
        let error = bad_binding
            .static_mapped_shape(
                &selection,
                None,
                ShellRowOperation::Associate { stable: false },
            )
            .err()
            .unwrap();
        assert!(error.to_string().contains("$_.wrong_field"));
        let unavailable: ShellRowProgram = "$4.tenant_id".parse()?;
        let error = unavailable
            .static_mapped_shape(
                &selection,
                None,
                ShellRowOperation::Associate { stable: false },
            )
            .err()
            .unwrap();
        assert!(error.to_string().contains("row binding $4 is unavailable"));
        Ok(())
    }

    #[test]
    fn map_values_of_typed_entries_remains_keyed_during_shape_inspection() -> Result<()> {
        let entries = ShellPipelineShape::reflected(Vec::<ShellMappedEntry>::SHAPE);
        let values: ShellRowProgram = "$_".parse()?;
        let output = values.static_mapped_shape(
            &entries,
            None,
            ShellRowOperation::MapValues { stable: false },
        )?;
        assert!(
            output
                .and_then(|output| output.source_shape())
                .is_some_and(|shape| shape.is_shape(Vec::<ShellMappedEntry>::SHAPE))
        );
        Ok(())
    }
}
