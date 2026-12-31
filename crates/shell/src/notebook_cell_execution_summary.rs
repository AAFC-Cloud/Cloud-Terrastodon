use cloud_terrastodon_execution::ExecutionOrigin;
use facet::Facet;
use jiff::Timestamp;

/// Lightweight persisted metadata for one Notebook cell execution.
///
/// Typed outputs live in [`crate::NotebookSessionOutputs`] and optionally in
/// local notebook data. The roaming journal never receives new output previews.
#[derive(Debug, Clone, Eq, PartialEq, Facet)]
pub struct NotebookCellExecutionSummary {
    pub executed_at: Timestamp,
    pub actor: ExecutionOrigin,
    pub command: String,
    pub succeeded: bool,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub output_shape: Option<String>,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub row_count: Option<usize>,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub preview: Option<String>,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub error_summary: Option<String>,
    #[facet(default, skip_serializing_if = Vec::is_empty)]
    pub assigned_variables: Vec<String>,
    #[facet(default, skip_serializing_if = Vec::is_empty)]
    pub referenced_variables: Vec<String>,
}

impl NotebookCellExecutionSummary {
    pub const MAX_PREVIEW_CHARS: usize = 240;

    /// Truncate preview text to a bounded UTF-8 summary for this session’s History view.
    pub fn bounded_preview(text: &str) -> String {
        let trimmed = text.trim();
        let mut chars = trimmed.chars();
        let prefix: String = chars.by_ref().take(Self::MAX_PREVIEW_CHARS).collect();
        if chars.next().is_some() {
            format!("{prefix}…")
        } else {
            prefix
        }
    }
}

cloud_terrastodon_registry::register_thing!(NotebookCellExecutionSummary);
