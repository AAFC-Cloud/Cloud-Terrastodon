use crate::NotebookCellDisclosure;
use crate::NotebookCellExecutionSummary;
use crate::NotebookCellId;
use crate::NotebookCellKind;
use crate::NotebookCellName;
use crate::shell_token_stream::ShellTokenStream;
use crate::shell_variable_reference::ShellVariableReference;
use facet::Facet;
use std::collections::BTreeSet;

/// Materialized state of one Notebook cell at a specific [`crate::NotebookRevision`].
#[derive(Debug, Clone, Eq, PartialEq, Facet)]
pub struct NotebookCellState {
    #[facet(default)]
    pub save_results: bool,
    pub id: NotebookCellId,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub name: Option<NotebookCellName>,
    pub kind: NotebookCellKind,
    pub source: String,
    /// Expected payload type for the current expression, when known without running it.
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub output_type: Option<String>,
    #[facet(default)]
    pub disclosure: NotebookCellDisclosure,
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub last_execution: Option<NotebookCellExecutionSummary>,
    /// Variables written by this cell (`var set <name>` or `<name> = ...`).
    #[facet(default, skip_serializing_if = Vec::is_empty)]
    pub produces_variables: Vec<String>,
    /// Variables read by this cell (`var show <name>` or `$<name>`).
    #[facet(default, skip_serializing_if = Vec::is_empty)]
    pub consumes_variables: Vec<String>,
}

impl NotebookCellState {
    pub fn new(
        id: NotebookCellId,
        kind: NotebookCellKind,
        name: Option<NotebookCellName>,
        source: String,
        disclosure: NotebookCellDisclosure,
    ) -> Self {
        let (produces_variables, consumes_variables) =
            Self::extract_variable_dependencies(kind, &source);
        Self {
            save_results: false,
            id,
            name,
            kind,
            source,
            output_type: None,
            disclosure,
            last_execution: None,
            produces_variables,
            consumes_variables,
        }
    }

    pub fn update_source(&mut self, source: String) {
        let (produces, consumes) = Self::extract_variable_dependencies(self.kind, &source);
        self.source = source;
        self.output_type = None;
        self.produces_variables = produces;
        self.consumes_variables = consumes;
    }

    /// Statically extract produced (`var set`, `name = ...`) and consumed (`var show`, `$name`)
    /// variable names from a code cell's shell source for dependency inspection.
    pub fn extract_variable_dependencies(
        kind: NotebookCellKind,
        source: &str,
    ) -> (Vec<String>, Vec<String>) {
        if kind != NotebookCellKind::Code {
            return (Vec::new(), Vec::new());
        }
        let mut produces = BTreeSet::new();
        let mut consumes = BTreeSet::new();
        let statements =
            ShellTokenStream::split_top_level(source, &[';']).unwrap_or_else(|_| vec![source]);
        for statement in statements {
            let trimmed = statement.trim();
            if trimmed.is_empty() {
                continue;
            }
            let rhs = if let Some((name, value)) = ShellVariableReference::assignment(trimmed) {
                produces.insert(name.to_owned());
                value
            } else {
                trimmed
            };
            let stages =
                ShellTokenStream::split_top_level(rhs, &['|']).unwrap_or_else(|_| vec![rhs]);
            for stage in stages {
                let words: Vec<&str> = stage.split_whitespace().collect();
                let words = match words.as_slice() {
                    ["ct", rest @ ..] => rest,
                    other => other,
                };
                match words {
                    ["solicit", name, "as", _]
                    | ["var" | "variable", "set", "--", name, ..]
                    | ["var" | "variable", "set", name, ..]
                        if !name.starts_with('-') =>
                    {
                        produces.insert((*name).to_owned());
                    }
                    ["var" | "variable", "show", "--", name, ..]
                    | ["var" | "variable", "show", name, ..]
                        if !name.starts_with('-') =>
                    {
                        consumes.insert((*name).to_owned());
                    }
                    _ => {}
                }
                for token in words {
                    if let Ok(Some(reference)) = ShellVariableReference::parse(token) {
                        consumes.insert(reference.name.to_owned());
                    }
                }
            }
        }
        (
            produces.into_iter().collect(),
            consumes.into_iter().collect(),
        )
    }
}

cloud_terrastodon_registry::register_thing!(NotebookCellState);

#[cfg(test)]
mod tests {
    use super::NotebookCellState;
    use crate::NotebookCellKind;

    #[test]
    fn extracts_produced_and_consumed_variables_from_code_cells() {
        let (produces, consumes) = NotebookCellState::extract_variable_dependencies(
            NotebookCellKind::Code,
            "$groups = $seed | select items | var set cached; var show other",
        );
        assert_eq!(produces, ["cached", "groups"]);
        assert_eq!(consumes, ["other", "seed"]);

        let (md_prod, md_cons) = NotebookCellState::extract_variable_dependencies(
            NotebookCellKind::Markdown,
            "groups = $seed",
        );
        assert!(md_prod.is_empty());
        assert!(md_cons.is_empty());
    }
}
