use crate::NotebookCellDisclosure;
use crate::NotebookCellExecutionSummary;
use crate::NotebookCellId;
use crate::NotebookCellKind;
use crate::NotebookCellName;
use crate::NotebookId;
use crate::NotebookRevision;
use facet::Facet;

/// Structured projection returned by `notebook cell show`.
#[derive(Debug, Clone, Eq, PartialEq, Facet)]
pub struct NotebookCellShowView {
    pub notebook_id: NotebookId,
    pub revision: NotebookRevision,
    pub ordinal: usize,
    pub cell_id: NotebookCellId,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub name: Option<NotebookCellName>,
    pub kind: NotebookCellKind,
    pub disclosure: NotebookCellDisclosure,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub input: Option<String>,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub output_summary: Option<NotebookCellExecutionSummary>,
    #[facet(default, skip_serializing_if = Vec::is_empty)]
    pub produces_variables: Vec<String>,
    #[facet(default, skip_serializing_if = Vec::is_empty)]
    pub consumes_variables: Vec<String>,
}

cloud_terrastodon_registry::register_thing!(NotebookCellShowView);
