use crate::AgentApprovalStore;
use crate::ShellMappedEntry;
use crate::ShellPipelineShape;
use crate::ShellPipelineTrace;
use crate::ShellVariables;
use crate::shell_list_view::ShellListView;
use crate::shell_row_output::ShellRowOutput;
use crate::shell_row_program::ShellRowProgram;
use crate::shell_row_scope::ShellRowScope;
use crate::shell_row_selection::ShellRowSelection;
use crate::shell_row_value::ShellRowValue;
use crate::shell_row_value_expression::ShellRowValueExpression;
use crate::shell_scalar_list::shell_list_values;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ConcurrentIteratorExt;
use cloud_terrastodon_execution::ExecutionFuture;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use eyre::eyre;
use facet_value::VArray;
use facet_value::Value;
use facet_value::peek_to_value;
use std::num::NonZeroUsize;
use teamy_cancellation::CancellationScope;

/// How a row program contributes to the output collection.
#[derive(Clone, Copy)]
pub(crate) enum ShellRowOperation {
    Map,
    Associate { stable: bool },
    MapValues { stable: bool },
    Filter,
    Extend,
}

impl ShellRowOperation {
    pub fn validate(&self, program: &ShellRowProgram) -> Result<()> {
        match self {
            Self::Map | Self::Associate { .. } | Self::MapValues { .. } => (),
            Self::Extend => ensure!(
                matches!(program, ShellRowProgram::Record(_)),
                "extend requires named fields such as label = $_.name"
            ),
            Self::Filter => ensure!(
                matches!(program, ShellRowProgram::Expression(_)),
                "where requires a predicate"
            ),
        }
        Ok(())
    }

    pub fn invoke<'a>(
        self,
        input: Option<CliOutput>,
        program: ShellRowProgram,
        executor: &'a CloudTerrastodonExecutor,
        variables: Option<&'a ShellVariables>,
        parallelism: Option<NonZeroUsize>,
    ) -> ExecutionFuture<'a, CliOutput> {
        Box::pin(async move {
            self.invoke_scoped(
                input,
                &program,
                executor,
                variables,
                None,
                parallelism,
                None,
                true,
            )
            .await
        })
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "Row bindings, caller policy and parallelism are independent execution constraints"
    )]
    pub(crate) async fn invoke_scoped(
        self,
        input: Option<CliOutput>,
        program: &ShellRowProgram,
        executor: &CloudTerrastodonExecutor,
        variables: Option<&ShellVariables>,
        parent: Option<&ShellRowScope<'_>>,
        parallelism: Option<NonZeroUsize>,
        rule_store: Option<&AgentApprovalStore>,
        read_only: bool,
    ) -> Result<CliOutput> {
        self.validate(program)?;
        let uses_pipeline = program.admit(executor)?;
        let input =
            input.ok_or_else(|| eyre!("row operations require input from a previous command"))?;
        if matches!(self, Self::Map | Self::Associate { .. })
            && let Some(row) = Self::map_record(&input, executor.cancellation())?
        {
            // A single record often supplies both the list being mapped and
            // fields used inside the nested block. Return that block's value.
            let original = ShellRowValue::Reflected {
                value: &row,
                source: &input,
                index: None,
            };
            let scope = ShellRowScope::new(original, original, parent);
            let (output, _) = program
                .evaluate_output(scope, executor, variables, rule_store, read_only)
                .await?;
            return input.project_facet_output(output);
        }
        let input_rows = input
            .peek_facet_rows()
            .ok_or_else(|| eyre!("row operations require structured input"))?;
        if matches!(self, Self::MapValues { .. }) {
            ensure!(
                input_rows
                    .innermost_peek()
                    .into_list_like()
                    .is_ok_and(|rows| rows.def().t().is_type::<ShellMappedEntry>()),
                "map --values requires a keyed result from map"
            );
        }
        // Every row scope can borrow the same complete input. A nested map
        // may already receive an array materialized by an earlier stage.
        let materialized;
        let rows = if let Ok(value) = input_rows.innermost_peek().get::<Value>()
            && let Some(rows) = value.as_array()
        {
            rows
        } else {
            materialized = VArray::from(shell_list_values(input_rows, executor.cancellation())?);
            &materialized
        };
        let evaluate = async |executor: &CloudTerrastodonExecutor,
                              (index, row): (usize, &Value)| {
            let (key, row) = if matches!(self, Self::MapValues { .. }) {
                let entry = row
                    .as_object()
                    .ok_or_else(|| eyre!("expected a mapped entry"))?;
                (
                    entry
                        .get("key")
                        .ok_or_else(|| eyre!("mapped entry has no key"))?,
                    entry
                        .get("value")
                        .ok_or_else(|| eyre!("mapped entry has no value"))?,
                )
            } else {
                (row, row)
            };
            let source = ShellRowValue::Reflected {
                value: rows.as_ref(),
                source: &input,
                index: None,
            };
            let current = if matches!(self, Self::MapValues { .. }) {
                ShellRowValue::Dynamic(row)
            } else {
                ShellRowValue::Reflected {
                    value: row,
                    source: &input,
                    index: Some(index),
                }
            };
            let scope = ShellRowScope::new(source, current, parent);
            let (key_account, key_shape) = match self {
                Self::Associate { .. } => (
                    scope.group_key_account(),
                    current.peek().map(|peek| peek.shape()),
                ),
                Self::MapValues { .. } => input
                    .peek_facet_rows()
                    .and_then(ShellListView::new)
                    .and_then(|rows| rows.get(index))
                    .and_then(|entry| entry.get::<ShellMappedEntry>().ok())
                    .map(|entry| (entry.key_account, entry.key_shape))
                    .unwrap_or_default(),
                _ => (None, None),
            };
            if matches!(self, Self::Extend) {
                ensure!(
                    row.is_object(),
                    "extend requires record rows. Use select {{ item = $_ }} to wrap scalar rows."
                );
            }
            let mut value_shape = None;
            let (value, provenance) =
                if matches!(self, Self::Associate { .. } | Self::MapValues { .. }) {
                    program
                        .evaluate_output(scope, executor, variables, rule_store, read_only)
                        .await
                        .and_then(|(output, planned)| {
                            value_shape =
                                planned.or_else(|| ShellPipelineShape::from_output(&output));
                            ShellMappedEntry::materialize_result(output, executor.cancellation())
                        })
                } else {
                    program
                        .evaluate(scope, executor, variables, rule_store, read_only)
                        .await
                }
                .wrap_err_with(|| format!("processing row {}", index + 1))?;
            let result = match self {
                Self::Map => eyre::Ok(ShellRowOutput::Value(value)),
                Self::Associate { .. } | Self::MapValues { .. } => {
                    Ok(ShellRowOutput::Entry(ShellMappedEntry {
                        key: key.clone(),
                        value,
                        key_account,
                        key_shape,
                        value_shape,
                    }))
                }
                Self::Filter => {
                    if ShellRowValueExpression::truthy(&value) {
                        Ok(ShellRowOutput::Value(row.clone()))
                    } else {
                        Ok(ShellRowOutput::Excluded)
                    }
                }
                Self::Extend => {
                    let mut row = row.clone();
                    let record = row
                        .as_object_mut()
                        .ok_or_else(|| eyre!("extend requires record rows"))?;
                    let fields = value
                        .as_object()
                        .ok_or_else(|| eyre!("extend requires named fields"))?;
                    for (name, value) in fields.iter() {
                        executor.cancellation().bail_if_cancelled()?;
                        record.insert(name.clone(), value.clone());
                    }
                    Ok(ShellRowOutput::Value(row))
                }
            }?;
            eyre::Ok((index, result, provenance))
        };

        let mut entries = Vec::new();
        let mut output = Vec::new();
        let mut lineage = input.provenance().clone();
        let trace_rows = parent.is_none() && ShellPipelineTrace::track_rows(rows.len());
        let mut origins =
            (trace_rows || matches!(self, Self::Filter)).then(|| Vec::with_capacity(rows.len()));
        let mut push = |(index, row, p)| {
            if !matches!(row, ShellRowOutput::Excluded)
                && let Some(origins) = &mut origins
            {
                origins.push(index);
            }
            lineage = lineage.join(&p);
            match row {
                ShellRowOutput::Entry(entry) => entries.push(entry),
                ShellRowOutput::Value(value) => output.push(value),
                ShellRowOutput::Excluded => (),
            }
        };
        let rows = rows.iter().enumerate();
        // Scalar expressions never yield. Keep that path inline and schedule
        // row pipelines on linked child executors so their reads can overlap.
        if let Some(limit) = parallelism.filter(|_| uses_pipeline) {
            let execute = |child, row| async move { evaluate(&child, row).await };
            let completed = match self {
                Self::Associate { stable: false } | Self::MapValues { stable: false } => {
                    rows.map_concurrent_unordered(executor, limit, execute)
                        .await?
                }
                _ => rows.map_concurrent(executor, limit, execute).await?,
            };
            for row in completed {
                push(row);
            }
        } else {
            for row in rows {
                executor.cancellation().bail_if_cancelled()?;
                push(evaluate(executor, row).await?);
            }
        }
        if let Some(origins) = origins {
            if matches!(self, Self::Filter) {
                if lineage.has_hidden_content() {
                    lineage = lineage.mark_hidden().mark_predicate_tainted();
                } else if trace_rows {
                    ShellPipelineTrace::set_input_rows(origins.clone());
                }
                return ShellRowSelection::project(
                    input.with_provenance(lineage),
                    executor.cancellation(),
                    |_| Ok((origins, output)),
                );
            }
            if !lineage.has_hidden_content() {
                ShellPipelineTrace::set_input_rows(origins);
            }
        }
        let input = input.with_provenance(lineage);
        if matches!(self, Self::Associate { .. } | Self::MapValues { .. }) {
            input.project_facet(|_| Ok(entries))
        } else {
            input.project_facet(|_| Ok(output))
        }
    }

    fn map_record(input: &CliOutput, scope: &CancellationScope) -> Result<Option<Value>> {
        let value = input
            .peek_facet_rows()
            .ok_or_else(|| eyre!("map requires structured input"))?
            .innermost_peek();
        if value.into_list_like().is_ok() {
            return Ok(None);
        }
        if let Ok(row) = value.get::<Value>() {
            scope.bail_if_cancelled()?;
            return Ok(row.is_object().then(|| row.clone()));
        }
        if value.into_struct().is_err() {
            return Ok(None);
        }
        scope.bail_if_cancelled()?;
        let row = peek_to_value(value).wrap_err("reading the record for map")?;
        ensure!(row.is_object(), "map requires a list or record");
        Ok(Some(row))
    }
}
