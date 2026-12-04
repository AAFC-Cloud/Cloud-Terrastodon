/// The lifecycle action that produced a model-catalogue result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum AgentChatModelLoad {
    Initial,
    Refresh,
    StartServer,
}

impl AgentChatModelLoad {
    pub fn label(self) -> &'static str {
        match self {
            Self::Initial | Self::Refresh => "Load Ollama models",
            Self::StartServer => "Start Ollama",
        }
    }

    pub fn progress(self) -> &'static str {
        match self {
            Self::Initial | Self::Refresh => "Loading installed models…",
            Self::StartServer => "Starting Ollama…",
        }
    }

    pub fn failure(self) -> &'static str {
        match self {
            Self::Initial | Self::Refresh => "Could not load installed models",
            Self::StartServer => "Could not start Ollama or load its models",
        }
    }
}
