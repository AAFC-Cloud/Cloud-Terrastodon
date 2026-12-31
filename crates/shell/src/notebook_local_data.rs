use crate::NotebookCellId;
use crate::NotebookCellResult;
use crate::NotebookDataChange;
use crate::NotebookDataCursor;
use crate::NotebookId;
use crate::NotebookSnapshot;
use crate::ShellVariables;
use crate::saved_notebook_binding::SavedNotebookBinding;
use crate::saved_notebook_value::SavedNotebookValue;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_azure::ArbitraryJson;
use cloud_terrastodon_ctmp::digest;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;
use jiff::Timestamp;
use std::collections::BTreeMap;
use std::collections::HashSet;

/// One machine's latest opted-in values. Payloads decode independently so a
/// removed type does not prevent recovery of unrelated cells.
#[derive(Debug, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct NotebookLocalData {
    pub format_version: u32,
    pub notebook: NotebookId,
    pub generation: u64,
    // Retain invalidation markers without retaining cleared values or names.
    pub cleared: Option<Timestamp>,
    pub versions: BTreeMap<String, (u64, Timestamp)>,
    pub cells: BTreeMap<String, SavedNotebookBinding>,
    pub variables: BTreeMap<String, SavedNotebookBinding>,
    pub payloads: BTreeMap<String, ArbitraryJson>,
}
impl NotebookLocalData {
    pub fn empty(notebook: NotebookId) -> Self {
        Self {
            notebook,
            format_version: 2,
            generation: 0,
            cleared: None,
            versions: BTreeMap::new(),
            cells: BTreeMap::new(),
            variables: BTreeMap::new(),
            payloads: BTreeMap::new(),
        }
    }

    fn capture(
        &mut self,
        snapshot: &NotebookSnapshot,
        output: &CliOutput,
        writer: Option<NotebookCellId>,
    ) -> Result<SavedNotebookBinding> {
        let value = SavedNotebookValue::capture(output)?;
        let json = ArbitraryJson::try_from_facet(&value)?;
        let payload = digest(json.as_ref().as_bytes());
        self.payloads.entry(payload.clone()).or_insert(json);
        Ok(SavedNotebookBinding {
            payload,
            provenance: output.provenance().clone(),
            max_share_tokens: output.max_share_tokens(),
            writer,
            source_digest: writer
                .and_then(|id| snapshot.cells.iter().find(|cell| cell.id == id))
                .map(|cell| digest(cell.source.as_bytes())),
            revision: snapshot.revision,
            captured: Timestamp::now(),
        })
    }

    fn decode(&self, binding: &SavedNotebookBinding) -> Result<CliOutput> {
        let json = self
            .payloads
            .get(&binding.payload)
            .ok_or_else(|| eyre!("Missing notebook payload"))?;
        ensure!(
            digest(json.as_ref().as_bytes()) == binding.payload,
            "Notebook payload changed"
        );
        let value: SavedNotebookValue = facet_json::from_str(json.as_ref())?;
        let mut output = value.restore()?.with_provenance(binding.provenance.clone());
        if let Some(limit) = binding.max_share_tokens {
            output = output.with_max_share_tokens(limit);
        }
        Ok(output)
    }

    pub fn restore(&self, snapshot: &NotebookSnapshot) -> Result<ShellVariables> {
        let mut variables = ShellVariables::default();
        for (name, binding) in &self.variables {
            match self
                .decode(binding)
                .and_then(|output| variables.set(name, output))
            {
                Ok(()) => {
                    variables.restored_bindings.insert(name.clone());
                    if let Some(id) = binding.writer {
                        variables.writers.insert(name.clone(), id);
                    }
                }
                Err(error) => variables
                    .restore_errors
                    .push(format!("Variable {name}: {error:#}")),
            }
        }
        variables.begin_tracking_assignments();
        for cell in &snapshot.cells {
            variables
                .notebook_outputs
                .set_disclosure(snapshot.id, cell.id, cell.disclosure);
            if let Some(binding) = self.cells.get(&cell.id.to_string()) {
                match self.decode(binding) {
                    Ok(output) => {
                        variables.notebook_outputs.record(
                            snapshot.id,
                            cell.id,
                            None,
                            &cell.source,
                            NotebookCellResult::Success(output),
                        );
                        variables.restored.insert(cell.id, binding.captured);
                    }
                    Err(error) => variables
                        .restore_errors
                        .push(format!("Cell {}: {error:#}", cell.id)),
                }
            }
        }
        Ok(variables)
    }

    fn current(
        snapshot: &NotebookSnapshot,
        id: NotebookCellId,
        entry: &SavedNotebookBinding,
    ) -> bool {
        snapshot.cells.iter().any(|cell| {
            cell.id == id
                && cell.save_results
                && entry.source_digest.as_ref() == Some(&digest(cell.source.as_bytes()))
        })
    }

    pub fn retain_current(&mut self, snapshot: &NotebookSnapshot) {
        self.cells.retain(|key, b| {
            b.writer
                .is_some_and(|id| id.to_string() == *key && Self::current(snapshot, id, b))
        });
        self.variables.retain(|name, b| {
            if b.writer.is_some_and(|id| Self::current(snapshot, id, b)) {
                return true;
            }
            b.writer = None;
            b.source_digest = None;
            snapshot.saved_variables.contains(name)
        });
        let used = self
            .cells
            .values()
            .chain(self.variables.values())
            .map(|b| &b.payload)
            .collect::<HashSet<_>>();
        self.payloads.retain(|key, _| used.contains(key));
    }

    // Keep tombstones for cleared entries so a delayed save cannot recreate
    // them. A variable tombstone must not retain the cleared name in plain text.
    fn variable_key(name: &str) -> String {
        digest(name.as_bytes())
    }

    /// Version the whole write set, including bindings implicitly invalidated
    /// when their producer is rerun, edited, deleted or no longer saved.
    /// A rejected operation must leave both the generation and files untouched.
    pub fn begin_change(
        &mut self,
        snapshot: &NotebookSnapshot,
        cursor: Option<&NotebookDataCursor>,
        changes: &[NotebookDataChange],
    ) -> Result<bool> {
        let mut keys = HashSet::new();
        let mut producers = HashSet::new();
        let mut clear = false;
        for change in changes {
            match change {
                NotebookDataChange::Clear => clear = true,
                NotebookDataChange::Cell { id, bindings, .. } => {
                    producers.insert(*id);
                    keys.extend(bindings.iter().map(|(name, _)| Self::variable_key(name)));
                }
                NotebookDataChange::Variable { name, .. }
                | NotebookDataChange::ClearVariable(name) => {
                    keys.insert(Self::variable_key(name));
                }
                NotebookDataChange::Rename { from, to, .. } => {
                    keys.insert(Self::variable_key(from));
                    keys.insert(Self::variable_key(to));
                }
                NotebookDataChange::ClearCell(id) => {
                    producers.insert(*id);
                }
            }
        }
        for (id, binding) in &self.cells {
            if !binding
                .writer
                .is_some_and(|writer| Self::current(snapshot, writer, binding))
            {
                keys.insert(format!("cell-{id}"));
            }
        }
        for (name, binding) in &self.variables {
            let affected = match binding.writer {
                Some(id) => producers.contains(&id) || !Self::current(snapshot, id, binding),
                None => !snapshot.saved_variables.contains(name),
            };
            if affected {
                keys.insert(Self::variable_key(name));
            }
        }
        keys.extend(producers.iter().map(|id| format!("cell-{id}")));
        if !clear && keys.is_empty() {
            return Ok(false);
        }
        if let Some(cursor) = cursor {
            ensure!(
                cursor.status().generation <= self.generation,
                "Notebook data was replaced"
            );
            if clear {
                ensure!(
                    cursor.accepts(self.generation)
                        && self
                            .versions
                            .values()
                            .all(|(version, _)| cursor.accepts(*version)),
                    "Notebook data changed before it could be cleared. Refresh and retry"
                );
            } else {
                for key in keys.iter().map(String::as_str).chain(["clear"]) {
                    ensure!(
                        self.versions
                            .get(key)
                            .is_none_or(|(generation, _)| cursor.accepts(*generation)),
                        "A newer notebook write superseded this change. Refresh and retry"
                    );
                }
            }
        }
        self.generation = self
            .generation
            .checked_add(1)
            .ok_or_else(|| eyre!("Notebook generation exhausted"))?;
        let stamp = (self.generation, Timestamp::now());
        if clear {
            self.versions.clear();
            self.versions.insert("clear".into(), stamp);
            self.cleared = Some(stamp.1);
        }
        self.versions
            .extend(keys.into_iter().map(|key| (key, stamp)));
        Ok(true)
    }

    pub fn apply(
        &mut self,
        snapshot: &NotebookSnapshot,
        change: &NotebookDataChange,
        errors: &mut Vec<String>,
    ) -> Result<()> {
        match change {
            NotebookDataChange::Clear => {
                self.cells.clear();
                self.variables.clear();
            }
            NotebookDataChange::ClearCell(id) => {
                self.cells.remove(&id.to_string());
                self.invalidate_writer(snapshot, *id);
            }
            NotebookDataChange::ClearVariable(name) => {
                self.variables.remove(name);
            }
            NotebookDataChange::Rename { from, to, value } => {
                ensure!(
                    !self.variables.contains_key(to),
                    "Saved name already exists"
                );
                let previous = self.variables.remove(from);
                if snapshot.saved_variables.contains(to) {
                    let writer = previous.and_then(|entry| entry.writer);
                    let binding = self.capture(snapshot, value, writer)?;
                    self.variables.insert(to.clone(), binding);
                } else if let Some(binding) = previous {
                    self.variables.insert(to.clone(), binding);
                }
            }
            NotebookDataChange::Variable { name, value } => {
                if let Some(value) = value {
                    if snapshot.saved_variables.contains(name) {
                        let writer = self.variables.get(name).and_then(|b| b.writer);
                        self.variables.remove(name);
                        let binding = self.capture(snapshot, value, writer)?;
                        self.variables.insert(name.clone(), binding);
                    }
                } else {
                    self.variables.remove(name);
                }
            }
            NotebookDataChange::Cell {
                id,
                source_digest,
                result,
                bindings,
                ..
            } => {
                let cell = snapshot
                    .cells
                    .iter()
                    .find(|c| c.id == *id)
                    .ok_or_else(|| eyre!("Cell removed"))?;
                ensure!(
                    digest(cell.source.as_bytes()) == *source_digest,
                    "Cell source changed before save"
                );
                self.cells.remove(&id.to_string());
                self.invalidate_writer(snapshot, *id);
                if let Some(NotebookCellResult::Success(output)) = result.as_deref() {
                    for (name, _) in bindings {
                        self.variables.remove(name);
                    }
                    if cell.save_results {
                        match self.capture(snapshot, output, Some(*id)) {
                            Ok(saved) => {
                                self.cells.insert(id.to_string(), saved);
                            }
                            Err(error) => errors.push(format!("Cell {id}: {error:#}")),
                        }
                    }
                    for (name, value) in bindings {
                        if let Some(value) = value
                            && (cell.save_results || snapshot.saved_variables.contains(name))
                        {
                            match self.capture(snapshot, value, cell.save_results.then_some(*id)) {
                                Ok(binding) => {
                                    self.variables.insert(name.clone(), binding);
                                }
                                Err(error) => errors.push(format!("Variable {name}: {error:#}")),
                            }
                        }
                    }
                }
            }
        }
        Ok(())
    }

    fn invalidate_writer(&mut self, snapshot: &NotebookSnapshot, id: NotebookCellId) {
        self.variables.retain(|name, b| {
            if b.writer != Some(id) {
                return true;
            }
            b.writer = None;
            b.source_digest = None;
            snapshot.saved_variables.contains(name)
        });
    }
}
