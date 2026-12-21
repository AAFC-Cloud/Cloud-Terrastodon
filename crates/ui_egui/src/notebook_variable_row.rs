use crate::notebook_value_preview::notebook_value_preview;
use cloud_terrastodon_app::CliOutput;
use facet::Facet;

/// A searchable summary of a workspace binding. Inspect the actual typed
/// value only when the user expands the row.
#[derive(Facet)]
pub(crate) struct NotebookVariableRow {
    pub name: String,
    pub data_type: String,
    pub preview: String,
}

impl NotebookVariableRow {
    pub fn new(name: &str, value: &CliOutput, demo_mode: bool) -> Self {
        let peek = value.peek_facet();
        let data_type = match peek {
            Some(value) => value.shape().to_string(),
            None if value.live_handle().is_some() => "Live handle".to_owned(),
            None => "Text".to_owned(),
        };
        let preview = if value.provenance().has_hidden_content() || demo_mode {
            "Hidden".to_owned()
        } else if value.live_handle().is_some() {
            "Live handle".to_owned()
        } else if let Some(peek) = peek {
            notebook_value_preview(peek)
        } else {
            "Text output".to_owned()
        };
        Self {
            name: name.to_owned(),
            data_type,
            preview,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_execution::DisclosurePolicy;

    #[test]
    fn notebook_variable_preview_is_bounded_and_respects_disclosure() {
        let value = CliOutput::facet("café\n".repeat(100));
        let row = NotebookVariableRow::new("greeting", &value, false);
        assert_eq!(row.data_type, "String");
        assert!(row.preview.ends_with('…'));
        assert!(!row.preview.contains('\n'));
        assert_eq!(
            NotebookVariableRow::new("v", &value, true).preview,
            "Hidden"
        );
        let hidden = value.with_disclosure(DisclosurePolicy::Hidden);
        assert_eq!(
            NotebookVariableRow::new("v", &hidden, false).preview,
            "Hidden"
        );
        assert_eq!(
            NotebookVariableRow::new("rows", &CliOutput::facet(vec![1, 2]), false).preview,
            "2 items"
        );
    }
}
