use crate::CommandProfileId;
use crate::NotebookCellDisclosure;
use crate::NotebookCellExecutionSummary;
use crate::NotebookCellId;
use crate::NotebookCellKind;
use crate::NotebookCellName;
use crate::NotebookCellState;
use crate::NotebookRevision;
use cloud_terrastodon_execution::ExecutionOrigin;
use facet::Facet;

/// Event payload recorded in a Notebook's append-only NDJSON event log.
#[derive(Debug, Clone, Eq, PartialEq, Facet)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum NotebookEventKind {
    Created {
        title: String,
        human_profile_id: CommandProfileId,
        agent_profile_id: CommandProfileId,
    },
    Renamed {
        title: String,
    },
    RuleProfileSelected {
        profile_id: CommandProfileId,
    },
    ProfileChanged {
        principal: ExecutionOrigin,
        profile_id: CommandProfileId,
    },
    CellInserted {
        cell_id: NotebookCellId,
        index: usize,
        kind: NotebookCellKind,
        #[facet(default, skip_serializing_if = Option::is_none)]
        name: Option<NotebookCellName>,
        source: String,
        #[facet(default)]
        disclosure: NotebookCellDisclosure,
    },
    CellUpdated {
        cell_id: NotebookCellId,
        source: String,
        #[facet(default, skip_serializing_if = Option::is_none)]
        name: Option<NotebookCellName>,
    },
    CellRemoved {
        cell_id: NotebookCellId,
    },
    CellMoved {
        cell_id: NotebookCellId,
        to_index: usize,
    },
    CellDisclosureChanged {
        cell_id: NotebookCellId,
        disclosure: NotebookCellDisclosure,
    },
    CellExecuted {
        cell_id: NotebookCellId,
        summary: NotebookCellExecutionSummary,
    },
    SaveResults {
        cells: Vec<NotebookCellId>,
        enabled: bool,
    },
    SavedVariableRenamed {
        from: String,
        to: String,
    },
    SaveVariable {
        name: String,
        enabled: bool,
    },
    RevisionRestored {
        #[facet(default)]
        saved_variables: Vec<String>,
        from_revision: NotebookRevision,
        cells: Vec<NotebookCellState>,
    },
}

impl NotebookEventKind {
    /// Short human-readable summary of this event for History timeline views.
    pub fn summary(&self) -> String {
        match self {
            Self::Created { title, .. } => format!("Created notebook \"{title}\""),
            Self::Renamed { title } => format!("Renamed notebook to \"{title}\""),
            Self::RuleProfileSelected { profile_id } => {
                format!("Selected rule profile `{profile_id}`")
            }
            Self::ProfileChanged {
                principal,
                profile_id,
            } => format!("Set {} profile to `{profile_id}`", principal.label()),
            Self::CellInserted {
                index, kind, name, ..
            } => match name {
                Some(name) => format!("Inserted {kind} cell `{name}` at #{index}"),
                None => format!("Inserted {kind} cell at #{index}"),
            },
            Self::CellUpdated { name, .. } => match name {
                Some(name) => format!("Updated cell `{name}`"),
                None => "Updated cell source".to_owned(),
            },
            Self::CellRemoved { .. } => "Removed cell".to_owned(),
            Self::CellMoved { to_index, .. } => format!("Moved cell to #{to_index}"),
            Self::CellDisclosureChanged { disclosure, .. } => {
                format!("Changed cell disclosure to {}", disclosure.label())
            }
            Self::CellExecuted { summary, .. } => {
                let status = if summary.succeeded {
                    "succeeded"
                } else {
                    "failed"
                };
                format!("Executed cell ({status}): {}", summary.command)
            }
            Self::SaveResults { cells, enabled } => {
                format!("Save results for {} cells = {enabled}", cells.len())
            }
            Self::SavedVariableRenamed { from, to } => {
                format!("Renamed saved variable {from} to {to}")
            }
            Self::SaveVariable { name, enabled } => format!("Save variable {name} = {enabled}"),
            Self::RevisionRestored { from_revision, .. } => {
                format!("Restored revision r{from_revision}")
            }
        }
    }
}

cloud_terrastodon_registry::register_thing!(NotebookEventKind);
