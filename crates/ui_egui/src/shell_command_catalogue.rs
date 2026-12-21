use crate::notebook_cell::RenderedCellText;
use crate::shell_command_row::ShellCommandRow;
use cloud_terrastodon_mods::Snapshot;
use cloud_terrastodon_shell::AgentShellCommand;
use cloud_terrastodon_shell::CloudTerrastodonShellContext;
use eyre::Result;
use std::collections::HashMap;
use std::sync::Arc;

/// Rows and expanded Figue help belong to the same mounted set of commands.
/// Hold the snapshot alive so it cannot be replaced at the same address.
#[derive(Clone, Default)]
pub(crate) struct ShellCommandCatalogue {
    snapshot: Option<Arc<Snapshot>>,
    pub rows: Arc<Vec<ShellCommandRow>>,
    pub help: HashMap<String, Arc<RenderedCellText>>,
}

impl ShellCommandCatalogue {
    pub fn for_snapshot(cached: Option<Self>, snapshot: Option<&Arc<Snapshot>>) -> Result<Self> {
        if let Some(catalogue) = cached
            && catalogue.snapshot.as_ref().map(Arc::as_ptr) == snapshot.map(Arc::as_ptr)
        {
            return Ok(catalogue);
        }
        let commands =
            AgentShellCommand::discover(&CloudTerrastodonShellContext::notebook(), false)?;
        let rows = commands
            .into_iter()
            .filter(|(name, _)| !name.starts_with("tool-result "))
            .map(|(name, description)| ShellCommandRow::new(name, description))
            .collect();
        Ok(Self {
            snapshot: snapshot.cloned(),
            rows: Arc::new(rows),
            help: HashMap::new(),
        })
    }
}
