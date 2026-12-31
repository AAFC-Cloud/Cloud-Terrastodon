use crate::NotebookCellId;
use crate::NotebookRevision;
use cloud_terrastodon_execution::ValueProvenance;
use facet::Facet;
use jiff::Timestamp;

/// Disclosure belongs to the particular binding even when its bytes are shared.
#[derive(Clone, Debug, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct SavedNotebookBinding {
    pub payload: String,
    pub provenance: ValueProvenance,
    pub max_share_tokens: Option<u64>,
    pub writer: Option<NotebookCellId>,
    pub source_digest: Option<String>,
    pub revision: NotebookRevision,
    pub captured: Timestamp,
}
