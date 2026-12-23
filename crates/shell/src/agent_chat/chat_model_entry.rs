use super::ChatModelSelector;
use super::ChatModelSource;
use cloud_terrastodon_ctmp::ModelBackendInfo;
use cloud_terrastodon_ollama_types::OllamaModel;
use cloud_terrastodon_ollama_types::OllamaModelCapability;
use cloud_terrastodon_ollama_types::OllamaModelName;
use eyre::Result;

/// One selectable model discovered from either built-in Ollama or an active CTMP v3 model backend.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatModelEntry {
    /// Canonical model selector persisted on durable chats (`qwen3:8b` or `ctmp:<mod-id>/<model-id>`).
    pub selector: OllamaModelName,
    /// Human-facing model label displayed in cards and tables.
    pub display_name: String,
    pub source: ChatModelSource,
    pub model_maximum_context: Option<u64>,
    pub loaded_context: Option<u64>,
    pub configured_context: Option<u64>,
    pub size_bytes: Option<u64>,
    pub supports_completion: bool,
    pub supports_tools: bool,
    pub supports_thinking: bool,
    pub supports_vision: bool,
    pub remote: bool,
    pub family: Option<String>,
    pub parameter_size: Option<String>,
    pub ollama_model: Option<OllamaModel>,
}

impl ChatModelEntry {
    pub fn from_ollama(
        model: OllamaModel,
        model_maximum_context: Option<u64>,
        loaded_context: Option<u64>,
        configured_context: Option<u64>,
    ) -> Self {
        let supports_completion = model.capabilities.is_empty()
            || model
                .capabilities
                .contains(&OllamaModelCapability::Completion);
        let supports_tools = model.capabilities.contains(&OllamaModelCapability::Tools);
        let supports_thinking = model
            .capabilities
            .contains(&OllamaModelCapability::Thinking);
        let supports_vision = model.capabilities.contains(&OllamaModelCapability::Vision);
        let remote = model.remote_model.is_some() || model.remote_host.is_some();
        let family = model
            .details
            .as_ref()
            .map(|details| details.family.clone())
            .filter(|value| !value.is_empty());
        let parameter_size = model
            .details
            .as_ref()
            .map(|details| details.parameter_size.clone())
            .filter(|value| !value.is_empty());
        let maximum = model
            .details
            .as_ref()
            .and_then(|details| details.context_length)
            .filter(|&length| length > 0)
            .or(model_maximum_context);
        Self {
            selector: model.name.clone(),
            display_name: model.name.as_str().to_owned(),
            source: ChatModelSource::Ollama,
            model_maximum_context: maximum,
            loaded_context,
            configured_context,
            size_bytes: Some(model.size),
            supports_completion,
            supports_tools,
            supports_thinking,
            supports_vision,
            remote,
            family,
            parameter_size,
            ollama_model: Some(model),
        }
    }

    pub fn from_ctmp(mod_id: &str, info: ModelBackendInfo) -> Result<Self> {
        let selector = ChatModelSelector::ctmp(mod_id, info.id.clone())?.to_model_name()?;
        let display_name = info
            .display_name
            .filter(|value| !value.trim().is_empty())
            .unwrap_or(info.id);
        let provider_label = if info.provider_label.trim().is_empty() {
            mod_id.to_owned()
        } else {
            info.provider_label
        };
        Ok(Self {
            selector,
            display_name,
            source: ChatModelSource::Ctmp {
                mod_id: mod_id.to_owned(),
                provider_label,
            },
            model_maximum_context: info.context_window_tokens.filter(|&n| n > 0),
            loaded_context: info.loaded_context_tokens.filter(|&n| n > 0),
            configured_context: None,
            size_bytes: None,
            supports_completion: true,
            supports_tools: info.supports_tools,
            supports_thinking: info.supports_thinking,
            supports_vision: info.supports_vision,
            remote: false,
            family: info.family,
            parameter_size: info.parameter_size,
            ollama_model: None,
        })
    }

    pub fn capabilities_summary(&self) -> String {
        if let Some(model) = &self.ollama_model {
            let mut summary = if model.capabilities.is_empty() {
                "Capabilities unavailable".to_owned()
            } else {
                model
                    .capabilities
                    .iter()
                    .map(OllamaModelCapability::as_str)
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            if self.remote {
                summary.push_str(" · Remote");
            }
            return summary;
        }
        let mut caps = vec!["completion"];
        if self.supports_tools {
            caps.push("tools");
        }
        if self.supports_thinking {
            caps.push("thinking");
        }
        if self.supports_vision {
            caps.push("vision");
        }
        caps.join(", ")
    }
}
