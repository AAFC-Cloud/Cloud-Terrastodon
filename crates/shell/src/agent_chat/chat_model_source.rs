/// Provider that serves one entry in the unified Agent Chat model catalogue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChatModelSource {
    Ollama,
    Ctmp {
        mod_id: String,
        provider_label: String,
    },
}

impl ChatModelSource {
    pub fn label(&self) -> &str {
        match self {
            Self::Ollama => "Ollama",
            Self::Ctmp { provider_label, .. } => provider_label.as_str(),
        }
    }
}
