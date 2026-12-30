use crate::ShellMappedEntry;
use crate::ShellPipelineShape;
use crate::shell_review_step::ShellReviewStep;
use crate::shell_row_expression::ShellRowExpression;
use crate::shell_row_operation::ShellRowOperation;
use crate::shell_row_program::ShellRowProgram;
use crate::shell_row_scope::ShellRowScope;
use crate::shell_row_scope::ShellRowShapeScope;
use eyre::Result;
use facet::Facet;
use facet_value::Value;

/// Type and review information for a single use of a row program.
/// Each field or predicate term contributes its own pipeline in source order.
#[derive(Default)]
pub struct PlannedRows {
    pub output_shape: Option<ShellPipelineShape>,
    pub(crate) pipelines: Vec<Vec<ShellReviewStep>>,
}

impl PlannedRows {
    /// Scope checks also need to see every possible command before an input
    /// type is available. Leave receiver-dependent calls unbound on that pass.
    pub(crate) fn unbound(program: &ShellRowProgram) -> Result<Vec<Vec<ShellReviewStep>>> {
        let mut plan = Self::default();
        plan.program(program, None)?;
        Ok(plan.pipelines)
    }

    pub(crate) fn plan(
        program: &ShellRowProgram,
        input: Option<ShellPipelineShape>,
        parent: Option<&ShellRowShapeScope<'_>>,
        operation: ShellRowOperation,
    ) -> Result<Self> {
        operation.validate(program)?;
        if let Some(shape) = input.as_ref()
            && matches!(
                operation,
                ShellRowOperation::Map | ShellRowOperation::Associate { .. }
            )
            && let Some(source) = shape.source_shape()
            && let Some(inner) = ShellPipelineShape::innermost(source)
            && inner
                .effective_proxy(Some("json"))
                .map_or(inner, |proxy| proxy.shape)
                .scalar_type()
                .is_some()
        {
            eyre::bail!("map requires a list or record, but {source} serializes as a scalar");
        }
        let rows = input.as_ref().and_then(ShellPipelineShape::row_input);
        let (container, item, list) = rows
            .map(|(container, item, list)| (container, Some(item), list))
            .unwrap_or_default();
        let current = match operation {
            ShellRowOperation::MapValues { .. } => match &input {
                Some(ShellPipelineShape::Projection { fields, list: true }) => fields
                    .iter()
                    .find(|(name, _)| name == "value")
                    .map(|(_, shape)| *shape)
                    .or(Some(Value::SHAPE)),
                _ => Some(Value::SHAPE),
            },
            _ => item,
        };
        let scope = ShellRowScope::new(container, current, parent);
        let mut plan = Self::default();
        let result = plan.program(program, Some(scope))?;
        plan.output_shape = match operation {
            ShellRowOperation::Filter => input.and_then(ShellPipelineShape::materialized_rows),
            ShellRowOperation::Extend => None,
            ShellRowOperation::MapValues { .. } => {
                if list && item.is_some_and(|s| s.is_type::<ShellMappedEntry>()) {
                    Some(ShellPipelineShape::reflected(
                        Vec::<ShellMappedEntry>::SHAPE,
                    ))
                } else if let Some(ShellPipelineShape::Projection { fields, list: true }) = input
                    && fields.len() == 2
                    && fields[0].0 == "key"
                    && fields[1].0 == "value"
                {
                    let value_shape = result
                        .as_ref()
                        .and_then(ShellPipelineShape::source_shape)
                        .unwrap_or(Value::SHAPE);
                    Some(ShellPipelineShape::Projection {
                        fields: vec![
                            ("key".to_owned(), fields[0].1),
                            ("value".to_owned(), value_shape),
                        ],
                        list: true,
                    })
                } else {
                    None
                }
            }
            ShellRowOperation::Map
                if matches!(
                    input,
                    Some(ShellPipelineShape::Projection { list: false, .. })
                ) =>
            {
                result
            }
            _ if item.is_none() => None,
            ShellRowOperation::Associate { .. } if list => {
                let key_shape = item.unwrap_or(Value::SHAPE);
                let value_shape = result
                    .as_ref()
                    .and_then(ShellPipelineShape::source_shape)
                    .unwrap_or(Value::SHAPE);
                Some(ShellPipelineShape::Projection {
                    fields: vec![
                        ("key".to_owned(), key_shape),
                        ("value".to_owned(), value_shape),
                    ],
                    list: true,
                })
            }
            ShellRowOperation::Map if list => result.and_then(|shape| match shape {
                ShellPipelineShape::Projection {
                    fields,
                    list: false,
                } => Some(ShellPipelineShape::Projection { fields, list: true }),
                ShellPipelineShape::Foreign(foreign) => {
                    Some(ShellPipelineShape::Foreign(foreign.into_list()))
                }
                _ => shape.source_shape().map(ShellPipelineShape::List),
            }),
            ShellRowOperation::Map | ShellRowOperation::Associate { .. } => result,
        };
        Ok(plan)
    }

    fn program(
        &mut self,
        program: &ShellRowProgram,
        scope: Option<ShellRowShapeScope<'_>>,
    ) -> Result<Option<ShellPipelineShape>> {
        match program {
            ShellRowProgram::Expression(expression) => self.expression(expression, scope),
            ShellRowProgram::Record(fields) => {
                let mut projected = Vec::new();
                for (name, expression) in fields {
                    // A dynamic field cannot suppress validation of later fields.
                    if let Some(shape) = self.expression(expression, scope)?
                        && let Some(field) = shape.source_shape()
                    {
                        projected.push((name.clone(), field));
                    }
                }
                Ok(
                    (projected.len() == fields.len()).then_some(ShellPipelineShape::Projection {
                        fields: projected,
                        list: false,
                    }),
                )
            }
        }
    }

    fn expression(
        &mut self,
        expression: &ShellRowExpression,
        scope: Option<ShellRowShapeScope<'_>>,
    ) -> Result<Option<ShellPipelineShape>> {
        match expression {
            ShellRowExpression::Value(value) => match scope {
                Some(scope) => {
                    value.validate_required_references(scope)?;
                    value.static_shape(scope)
                }
                None => Ok(None),
            },
            ShellRowExpression::Pipeline(pipeline) => {
                let (shape, steps) = pipeline.plan(scope)?;
                self.pipelines.push(steps);
                Ok(shape)
            }
            ShellRowExpression::All(terms) => {
                for term in terms {
                    self.expression(term, scope)?;
                }
                Ok(Some(ShellPipelineShape::reflected(bool::SHAPE)))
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
                    PlannedRows::plan(&program, Some(selection.clone()), None, ShellRowOperation::Map)?.output_shape,
                    Some(ShellPipelineShape::List(shape)) if shape.is_shape(Vec::<Arc<EntraDirectoryObject>>::SHAPE)
                ),
                "{source}"
            );
        }

        let bad_binding: ShellRowProgram = "$0.groups | % { az ad group member list --group-id $_.wrong_field --tenant $0.tenant_id }".parse()?;
        let error = PlannedRows::plan(
            &bad_binding,
            Some(selection.clone()),
            None,
            ShellRowOperation::Associate { stable: false },
        )
        .err()
        .unwrap();
        assert!(error.to_string().contains("$_.wrong_field"));
        let unavailable: ShellRowProgram = "$4.tenant_id".parse()?;
        let error = PlannedRows::plan(
            &unavailable,
            Some(selection.clone()),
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
        let plan = PlannedRows::plan(
            &values,
            Some(entries),
            None,
            ShellRowOperation::MapValues { stable: false },
        )?;
        assert!(
            plan.output_shape
                .and_then(|output| output.source_shape())
                .is_some_and(|shape| shape.is_shape(Vec::<ShellMappedEntry>::SHAPE))
        );
        Ok(())
    }
}
