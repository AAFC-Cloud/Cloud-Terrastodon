use crate::NotebookCellId;
use crate::NotebookCellResult;
use crate::NotebookDataChange;
use crate::NotebookId;
use crate::NotebookSnapshot;
use crate::ShellVariables;
use crate::saved_notebook_binding::SavedNotebookBinding;
use crate::saved_notebook_value::SavedNotebookValue;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_azure::ArbitraryJson;
use cloud_terrastodon_ctmp::digest;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;
use jiff::Timestamp;
use std::collections::BTreeMap;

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
        if !self.payloads.contains_key(&payload) {
            let decoded: SavedNotebookValue = facet_json::from_str(json.as_ref())?;
            decoded
                .restore()
                .wrap_err("Checking saved value can be reopened")?;
            self.payloads.insert(payload.clone(), json);
        }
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

    pub fn retain_current(&mut self, snapshot: &NotebookSnapshot) {
        let current = |id: NotebookCellId, entry: &SavedNotebookBinding| {
            snapshot.cells.iter().any(|cell| {
                cell.id == id
                    && cell.save_results
                    && entry.source_digest.as_ref() == Some(&digest(cell.source.as_bytes()))
            })
        };
        self.cells.retain(|key, b| {
            b.writer
                .is_some_and(|id| id.to_string() == *key && current(id, b))
        });
        self.variables.retain(|name, b| {
            if b.writer.is_some_and(|id| current(id, b)) {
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
            .collect::<std::collections::HashSet<_>>();
        self.payloads.retain(|key, _| used.contains(key));
    }

    pub fn apply(
        &mut self,
        snapshot: &NotebookSnapshot,
        change: &NotebookDataChange,
    ) -> Result<()> {
        let now = Timestamp::now();
        let cell_key = |id: NotebookCellId| format!("cell-{id}");
        let variable_key = |name: &str| digest(name.as_bytes());
        let (queued, keys) = match change {
            NotebookDataChange::Cell {
                queued,
                id,
                bindings,
                ..
            } => {
                let mut keys = vec![cell_key(*id)];
                keys.extend(bindings.iter().map(|(name, _)| variable_key(name)));
                (*queued, keys)
            }
            NotebookDataChange::Variable { queued, name, .. } => {
                (*queued, vec![variable_key(name)])
            }
            NotebookDataChange::Rename { from, to } => {
                (now, vec![variable_key(from), variable_key(to)])
            }
            NotebookDataChange::ClearCell(id) => (now, vec![cell_key(*id)]),
            NotebookDataChange::ClearVariable(name) => (now, vec![variable_key(name)]),
            NotebookDataChange::Clear => (now, vec![]),
        };
        ensure!(
            self.cleared.is_none_or(|at| queued >= at)
                && keys.iter().all(|key| {
                    self.versions.get(key).is_none_or(|(generation, at)| {
                        *generation <= self.generation && queued >= *at
                    })
                }),
            "A newer notebook write superseded this save"
        );
        for key in keys {
            self.versions.insert(key, (self.generation, queued));
        }
        match change {
            NotebookDataChange::Clear => {
                self.versions.clear();
                self.cleared = Some(now);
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
            NotebookDataChange::Rename { from, to } => {
                ensure!(
                    !self.variables.contains_key(to),
                    "Saved name already exists"
                );
                if let Some(binding) = self.variables.remove(from) {
                    self.variables.insert(to.clone(), binding);
                }
            }
            NotebookDataChange::Variable { name, value, .. } => {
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
                    let mut errors = Vec::new();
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
                    ensure!(errors.is_empty(), "{}", errors.join(", "));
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
