use crate::NotebookCellId;
use crate::NotebookCellResult;
use crate::NotebookId;
use crate::ShellVariables;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_ctmp::digest;
use jiff::Timestamp;
use std::sync::Arc;

/// A local edit retains the exact completed value while the background writer waits.
pub enum NotebookDataChange {
    Cell {
        queued: Timestamp,
        id: NotebookCellId,
        source_digest: String,
        result: Option<Arc<NotebookCellResult>>,
        bindings: Vec<(String, Option<CliOutput>)>,
    },
    Variable {
        queued: Timestamp,
        name: String,
        value: Option<Box<CliOutput>>,
    },
    Rename {
        from: String,
        to: String,
    },
    ClearCell(NotebookCellId),
    ClearVariable(String),
    Clear,
}

impl NotebookDataChange {
    pub fn cell(
        notebook: NotebookId,
        id: NotebookCellId,
        source: &str,
        variables: &ShellVariables,
        assigned: &[String],
    ) -> Self {
        let result = variables
            .notebook_outputs
            .get(notebook, id, None, Some(source));
        let bindings = assigned
            .iter()
            .filter(|name| !variables.is_temporary(name))
            .map(|name| {
                (
                    name.clone(),
                    variables.get(name).map(CliOutput::clone_value),
                )
            })
            .collect();
        Self::Cell {
            queued: Timestamp::now(),
            id,
            source_digest: digest(source.as_bytes()),
            result,
            bindings,
        }
    }
    pub fn variable(name: String, variables: &ShellVariables) -> Self {
        Self::Variable {
            queued: Timestamp::now(),
            value: variables
                .get(&name)
                .map(CliOutput::clone_value)
                .map(Box::new),
            name,
        }
    }
}
