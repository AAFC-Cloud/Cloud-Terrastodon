use crate::AgentShellCommand;
use crate::ShellComparison;
use crate::shell_row_selection::ShellRowSelection;
use crate::shell_row_value_expression::ShellRowValueExpression;
use crate::shell_scalar_list::shell_list_values;
use cloud_terrastodon_app::CliOutput;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;
use facet_value::ValueType;
use std::cmp::Ordering;
use teamy_cancellation::CancellationScope;

/// Order a collection by its scalar values or a field in each row.
#[derive(Clone, Facet)]
pub struct SortCommand {
    /// Field or dotted field path. Omit it to sort scalar rows by value.
    #[facet(figue::positional)]
    pub field: Option<String>,

    /// Sort largest values first.
    #[facet(figue::named, default)]
    pub descending: bool,
}

impl SortCommand {
    pub(crate) fn validate(&self) -> Result<()> {
        ensure!(
            self.field
                .as_deref()
                .is_none_or(|path| path.split('.').all(|part| !part.is_empty())),
            "sort requires a field name between dots",
        );
        Ok(())
    }

    pub(crate) fn prepare(&self) -> Result<(&'static AgentShellCommand, String, bool)> {
        self.validate()?;
        let command = AgentShellCommand::for_args(self)?;
        Ok((command, command.name.clone(), false))
    }

    pub(crate) fn invoke(
        self,
        input: Option<CliOutput>,
        scope: &CancellationScope,
    ) -> Result<CliOutput> {
        self.validate()?;
        let input = input.ok_or_else(|| eyre!("sort requires a list from a previous command"))?;
        ShellRowSelection::project(input, scope, |value| {
            let rows = shell_list_values(value, scope).wrap_err("sort requires a list")?;
            let mut keyed = Vec::with_capacity(rows.len());
            for (index, row) in rows.into_iter().enumerate() {
                scope.bail_if_cancelled()?;
                let key = match self.field.as_deref() {
                    Some(path) => ShellRowValueExpression::lookup(&row, path.split('.'))
                        .wrap_err_with(|| {
                            format!("reading sort field {path:?} on row {}", index + 1)
                        })?,
                    None => &row,
                };
                ensure!(
                    matches!(
                        key.value_type(),
                        ValueType::Null
                            | ValueType::Bool
                            | ValueType::Number
                            | ValueType::String
                            | ValueType::Bytes
                            | ValueType::Uuid
                            | ValueType::Char
                    ) && key.partial_cmp(key).is_some(),
                    "sort requires orderable scalar keys (row {})",
                    index + 1,
                );
                keyed.push((key.clone(), (index, row)));
            }
            keyed.sort_by(|(left, _), (right, _)| {
                let order = ShellComparison::ordering(left, right).unwrap_or(Ordering::Equal);
                if self.descending {
                    order.reverse()
                } else {
                    order
                }
            });
            scope.bail_if_cancelled()?;
            Ok(keyed.into_iter().map(|(_, row)| row).unzip())
        })
    }
}

cloud_terrastodon_registry::register_agent_command!(SortCommand, effects = []);

#[cfg(test)]
mod tests {
    use super::*;
    use facet_value::VArray;
    use facet_value::Value;
    use teamy_cancellation::CancellationToken;

    #[test]
    fn sorts_nested_fields_stably_and_scalar_numbers_numerically() -> Result<()> {
        CancellationToken::new().with_scope(|scope| {
            let input: Value = facet_json::from_str(
                r#"[{"name":"first","meta":{"count":10}},{"name":"small","meta":{"count":2}},{"name":"second","meta":{"count":10}}]"#,
            )?;
            let output = SortCommand {
                field: Some("meta.count".to_owned()),
                descending: true,
            }.invoke(Some(CliOutput::facet(input)), &scope)?;
            let rows = output.peek_facet().unwrap().get::<Vec<Value>>()?;
            let names = rows.iter().map(|row| row.as_object().unwrap()["name"].as_string().unwrap().as_str()).collect::<Vec<_>>();
            assert_eq!(names, ["first", "second", "small"]);

            let large = Value::from(9_007_199_254_740_993_u64);
            let rounded = Value::from(9_007_199_254_740_992_f64);
            let numbers: VArray = [large, Value::from(10), rounded, Value::from(2)].into_iter().collect();
            let output = SortCommand { field: None, descending: false }
                .invoke(Some(CliOutput::facet(Value::from(numbers))), &scope)?;
            let rows = output.peek_facet().unwrap().get::<Vec<Value>>()?;
            assert_eq!(rows[..2], [Value::from(2), Value::from(10)]);
            assert!(rows[2].as_number().unwrap().is_float());
            assert_eq!(rows[3].as_number().unwrap().to_u128(), Some(9_007_199_254_740_993));
            Ok(())
        })
    }
}
