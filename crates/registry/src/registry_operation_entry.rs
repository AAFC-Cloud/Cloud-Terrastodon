use crate::Effect;
use crate::RegisteredShape;
use facet::Facet;

/// Linked execution contract or shell command capability, without any bound values.
#[derive(Debug, Clone, Facet)]
pub struct RegistryOperationEntry {
    pub request: RegisteredShape,
    pub name: String,
    pub output: Option<RegisteredShape>,
    pub output_name: Option<String>,
    pub effects: Vec<Effect>,
    pub subspaces: Vec<String>,
    pub module: Option<String>,
    pub registration: Option<String>,
    pub shell_command: bool,
    pub description: String,
}
crate::register_thing!(RegistryOperationEntry);
