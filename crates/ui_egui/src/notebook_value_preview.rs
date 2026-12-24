use crate::reflected_value::ReflectedValue;
use crate::reflected_value::ReflectedValueCloudExt;
use cloud_terrastodon_shell::NotebookCellExecutionSummary;
use facet_reflect::Peek;

/// One line of a visible notebook value. Prefer a record's identifying field
/// and respect the reflected table's field visibility when looking it up.
pub(crate) fn notebook_value_preview(peek: Peek<'_, 'static>) -> String {
    let row = ReflectedValue::from_peek(peek.innermost_peek());
    let text = if let Some(text) = peek.as_str() {
        NotebookCellExecutionSummary::bounded_preview(text)
    } else {
        row.cloud_table_text()
            .or_else(|| {
                ["display_name", "name", "id", "value"]
                    .iter()
                    .find_map(|field| row.field(field)?.cloud_table_text())
            })
            .or_else(|| row.table_compound_summary())
            .map(|text| NotebookCellExecutionSummary::bounded_preview(&text))
            .unwrap_or_else(|| "…".to_string())
    };
    text.replace(['\n', '\r', '\t'], " ")
}
