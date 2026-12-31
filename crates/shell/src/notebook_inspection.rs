use facet::Facet;

/// Read-only views of an existing notebook.
#[derive(Clone, Copy, Debug, Facet, PartialEq, Eq, Hash)]
#[facet(rename_all = "kebab-case")]
#[repr(u8)]
pub enum NotebookInspection {
    Variables,
    History,
    Permissions,
}
