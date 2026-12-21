use crate::CommandProfileId;
use crate::NotebookId;
use crate::NotebookRevision;
use crate::NotebookSnapshot;
use facet::Facet;
use jiff::Timestamp;

/// Summary row representing one persisted Notebook for list tables and CLI discovery.
#[derive(Debug, Clone, Eq, PartialEq, Facet)]
pub struct NotebookSummary {
    pub id: NotebookId,
    pub title: String,
    pub revision: NotebookRevision,
    pub cell_count: usize,
    pub human_profile_id: CommandProfileId,
    pub agent_profile_id: CommandProfileId,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl From<&NotebookSnapshot> for NotebookSummary {
    fn from(snapshot: &NotebookSnapshot) -> Self {
        Self {
            id: snapshot.id,
            title: snapshot.title.clone(),
            revision: snapshot.revision,
            cell_count: snapshot.cells.len(),
            human_profile_id: snapshot.human_profile_id.clone(),
            agent_profile_id: snapshot.agent_profile_id.clone(),
            created_at: snapshot.created_at,
            updated_at: snapshot.updated_at,
        }
    }
}

cloud_terrastodon_registry::register_thing!(NotebookSummary);
