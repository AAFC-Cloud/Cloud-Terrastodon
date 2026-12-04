use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use facet_reflect::Peek;
use facet_value::Value;
use facet_value::peek_to_value;
use teamy_cancellation::CancellationScope;

/// Read a reflected or materialized list without converting scalar values to text.
pub(crate) fn shell_scalar_list(
    value: Peek<'_, 'static>,
    scope: &CancellationScope,
) -> Result<Vec<Value>> {
    shell_list_values(value, scope)?
        .into_iter()
        .map(|value| {
            ensure!(
                value.as_object().is_none() && value.as_array().is_none(),
                "expected a scalar entry, such as text, a number, or an ID"
            );
            Ok(value)
        })
        .collect()
}

/// Read the rows of a reflected or materialized list as Facet values.
pub(crate) fn shell_list_values(
    value: Peek<'_, 'static>,
    scope: &CancellationScope,
) -> Result<Vec<Value>> {
    let value = value.innermost_peek();
    if let Ok(dynamic) = value.get::<Value>()
        && let Some(array) = dynamic.as_array()
    {
        return array
            .iter()
            .map(|value| {
                scope.bail_if_cancelled()?;
                Ok(value.clone())
            })
            .collect();
    }
    value
        .into_list_like()
        .wrap_err("expected a list")?
        .iter()
        .map(|value| {
            scope.bail_if_cancelled()?;
            Ok(peek_to_value(value)?)
        })
        .collect()
}
