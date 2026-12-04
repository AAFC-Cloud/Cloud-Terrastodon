use facet::Facet;

/// A saved output's address and type, separate from its contents.
#[derive(Facet)]
pub(crate) struct ShellToolResultInfo {
    pub index: usize,
    pub type_name: Option<String>,
}
