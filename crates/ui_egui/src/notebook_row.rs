use crate::notebook_view::NotebookView;
use crate::portal_tab_target::PortalTabTarget;
use cloud_terrastodon_shell::CommandProfileId;
use cloud_terrastodon_shell::NotebookId;
use cloud_terrastodon_shell::NotebookSummary;
use facet::Facet;
use jiff::Timestamp;

/// Searchable, sortable row in the `PortalPage::Notebooks` inventory table.
#[derive(Facet)]
pub(crate) struct NotebookRow {
    pub title: String,
    pub id: NotebookId,
    pub revision: u64,
    pub created_at: Timestamp,
    pub cells: usize,
    pub profile: String,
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
        active: Option<&CommandProfileId>,
    ) -> Self {
        let label = |id: &CommandProfileId| {
            if id.follows_active() {
                active.map_or_else(
                    || "Follow default".to_owned(),
                    |current| format!("Follow default · {current}"),
                )
            } else {
                id.to_string()
            }
        };
        let profile = if summary.human_profile_id == summary.agent_profile_id {
            label(&summary.human_profile_id)
        } else {
            format!(
                "Human {} · Agent {}",
                label(&summary.human_profile_id),
                label(&summary.agent_profile_id)
            )
        };
        Self {
            title: summary.title.clone(),
            id: summary.id,
            revision: summary.revision.as_u64(),
            created_at: summary.created_at,
            cells: summary.cell_count,
            profile,
            write_grants,
            session,
            updated_at: summary.updated_at,
            target: NotebookView::Editor.target(summary.id),
        }
    }
}
