use facet::Facet;

/// Source of a notebook cell. Results, variables, and approvals belong to a run.
#[derive(Facet)]
#[repr(u8)]
pub enum ShellNotebookCell {
    Code(String),
    Markdown(String),
}
