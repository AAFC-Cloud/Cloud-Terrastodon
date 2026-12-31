use crate::CommandProfileId;
use crate::NotebookCellState;
use crate::NotebookEvent;
use crate::NotebookEventKind;
use crate::NotebookId;
use crate::NotebookRevision;
use cloud_terrastodon_execution::ExecutionOrigin;
use eyre::Result;
use eyre::bail;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;
use jiff::Timestamp;

/// Materialized Notebook state at a specific [`NotebookRevision`].
#[derive(Debug, Clone, Eq, PartialEq, Facet)]
pub struct NotebookSnapshot {
    pub id: NotebookId,
    pub title: String,
    pub revision: NotebookRevision,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    pub human_profile_id: CommandProfileId,
    pub agent_profile_id: CommandProfileId,
    #[facet(default)]
    pub saved_variables: Vec<String>,
    pub cells: Vec<NotebookCellState>,
}

impl NotebookSnapshot {
    /// Deterministically materialize a Notebook snapshot by replaying `events`
    /// up to `target_revision` (or the latest revision when `None`).
    pub fn replay(
        id: NotebookId,
        events: &[NotebookEvent],
        target_revision: Option<NotebookRevision>,
    ) -> Result<Self> {
        let first = events
            .first()
            .ok_or_else(|| eyre!("notebook {id} has no events"))?;
        let NotebookEventKind::Created {
            title,
            human_profile_id,
            agent_profile_id,
        } = &first.kind
        else {
            bail!("notebook {id} event log must begin with a Created event");
        };

        let mut snapshot = Self {
            id,
            title: title.clone(),
            revision: first.revision,
            created_at: first.timestamp,
            updated_at: first.timestamp,
            human_profile_id: human_profile_id.clone(),
            agent_profile_id: agent_profile_id.clone(),
            cells: Vec::new(),
            saved_variables: Vec::new(),
        };

        if let Some(target) = target_revision {
            let latest = events
                .last()
                .map(|event| event.revision)
                .unwrap_or(first.revision);
            ensure!(
                target <= latest,
                "requested revision r{target} exceeds latest revision r{latest} of notebook {id}"
            );
            if target == first.revision {
                return Ok(snapshot);
            }
        }

        for event in events.iter().skip(1) {
            if let Some(target) = target_revision
                && event.revision > target
            {
                break;
            }
            snapshot.apply(event);
        }

        Ok(snapshot)
    }

    /// Apply one event to advance this snapshot in place.
    pub fn apply(&mut self, event: &NotebookEvent) {
        self.revision = event.revision;
        self.updated_at = event.timestamp;
        match &event.kind {
            NotebookEventKind::Created {
                title,
                human_profile_id,
                agent_profile_id,
            } => {
                self.title = title.clone();
                self.human_profile_id = human_profile_id.clone();
                self.agent_profile_id = agent_profile_id.clone();
            }
            NotebookEventKind::Renamed { title } => {
                self.title = title.clone();
            }
            NotebookEventKind::RuleProfileSelected { profile_id } => {
                self.human_profile_id = profile_id.clone();
                self.agent_profile_id = profile_id.clone();
            }
            NotebookEventKind::ProfileChanged {
                principal,
                profile_id,
            } => match principal {
                ExecutionOrigin::User => self.human_profile_id = profile_id.clone(),
                ExecutionOrigin::Agent => self.agent_profile_id = profile_id.clone(),
            },
            NotebookEventKind::CellInserted {
                cell_id,
                index,
                kind,
                name,
                source,
                disclosure,
            } => {
                let insert_at = (*index).min(self.cells.len());
                self.cells.insert(
                    insert_at,
                    NotebookCellState::new(
                        *cell_id,
                        *kind,
                        name.clone(),
                        source.clone(),
                        *disclosure,
                    ),
                );
            }
            NotebookEventKind::CellUpdated {
                cell_id,
                source,
                name,
            } => {
                if let Some(cell) = self.cells.iter_mut().find(|cell| cell.id == *cell_id) {
                    cell.update_source(source.clone());
                    if name.is_some() {
                        cell.name = name.clone();
                    }
                }
            }
            NotebookEventKind::CellRemoved { cell_id } => {
                self.cells.retain(|cell| cell.id != *cell_id);
            }
            NotebookEventKind::CellMoved { cell_id, to_index } => {
                if let Some(from_index) = self.cells.iter().position(|cell| cell.id == *cell_id) {
                    let cell = self.cells.remove(from_index);
                    let insert_at = (*to_index).min(self.cells.len());
                    self.cells.insert(insert_at, cell);
                }
            }
            NotebookEventKind::CellDisclosureChanged {
                cell_id,
                disclosure,
            } => {
                if let Some(cell) = self.cells.iter_mut().find(|cell| cell.id == *cell_id) {
                    cell.disclosure = *disclosure;
                }
            }
            NotebookEventKind::CellExecuted { cell_id, summary } => {
                if let Some(cell) = self.cells.iter_mut().find(|cell| cell.id == *cell_id) {
                    cell.last_execution = Some(summary.clone());
                }
            }
            NotebookEventKind::SaveResults { cells, enabled } => {
                for cell in &mut self.cells {
                    if cells.contains(&cell.id) {
                        cell.save_results = *enabled;
                    }
                }
            }
            NotebookEventKind::SavedVariableRenamed { from, to } => {
                if self.saved_variables.contains(from) {
                    self.saved_variables
                        .retain(|name| name != from && name != to);
                    self.saved_variables.push(to.clone());
                }
            }
            NotebookEventKind::SaveVariable { name, enabled } => {
                self.saved_variables.retain(|n| n != name);
                if *enabled {
                    self.saved_variables.push(name.clone());
                }
            }
            NotebookEventKind::RevisionRestored {
                cells,
                saved_variables,
                ..
            } => {
                self.saved_variables.clone_from(saved_variables);
                self.cells = cells.clone();
            }
        }
    }

    /// Resolve a cell by 0-based ordinal (`"0"`, `"1"`, ...), [`crate::NotebookCellName`],
    /// or exact [`crate::NotebookCellId`] UUID string.
    pub fn resolve_cell(&self, selector: &str) -> Result<(usize, &NotebookCellState)> {
        let trimmed = selector.trim();
        if let Ok(ordinal) = trimmed.parse::<usize>() {
            let cell = self.cells.get(ordinal).ok_or_else(|| {
                eyre!(
                    "cell ordinal {ordinal} is out of range (notebook has {} cell(s))",
                    self.cells.len()
                )
            })?;
            return Ok((ordinal, cell));
        }
        if let Some((index, cell)) = self.cells.iter().enumerate().find(|(_, cell)| {
            cell.name
                .as_ref()
                .is_some_and(|name| name.as_str().eq_ignore_ascii_case(trimmed))
                || cell.id.to_string().eq_ignore_ascii_case(trimmed)
        }) {
            return Ok((index, cell));
        }
        bail!("no cell matching {selector:?} in notebook {}", self.id);
    }
}

cloud_terrastodon_registry::register_thing!(NotebookSnapshot);
