use crate::notebook_view::NotebookView;
use crate::portal_tab_target::PortalTabTarget;
use cloud_terrastodon_shell::NotebookSummary;
use facet::Facet;
use jiff::Timestamp;

/// Searchable, sortable row in the `PortalPage::Notebooks` inventory table.
#[derive(Facet)]
pub(crate) struct NotebookRow {
    pub title: String,
    pub revision: String,
    pub cells: usize,
    pub human_profile: String,
    pub agent_profile: String,
    pub write_grants: Option<usize>,
    pub session: String,
    pub updated_at: Timestamp,
    pub target: PortalTabTarget,
}

impl NotebookRow {
    pub fn from_summary(
        summary: &NotebookSummary,
        write_grants: Option<usize>,
        session: String,
    ) -> Self {
        Self {
            title: summary.title.clone(),
            revision: format!("r{}", summary.revision),
            cells: summary.cell_count,
            human_profile: summary.human_profile_id.to_string(),
            agent_profile: summary.agent_profile_id.to_string(),
            write_grants,
            session,
            updated_at: summary.updated_at,
            target: NotebookView::Editor.target(summary.id),
        }
    }
}
