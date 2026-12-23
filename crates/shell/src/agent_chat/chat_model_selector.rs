use cloud_terrastodon_ollama_types::OllamaModelName;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;

/// Parsed backend routing selector stored inside persisted [`OllamaModelName`] strings.
///
/// Built-in Ollama models use their native name (`qwen3:8b`, `library/model:latest`).
/// CTMP v3 model backends use the unambiguous `ctmp:<mod-id>/<model-id>` form so
/// durable chats and CLI commands remain backward-compatible.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChatModelSelector {
    Ollama(OllamaModelName),
    Ctmp { mod_id: String, model_id: String },
}

impl ChatModelSelector {
    pub const CTMP_PREFIX: &str = "ctmp:";

    pub fn parse(name: &OllamaModelName) -> Result<Self> {
        let raw = name.as_str();
        let Some(rest) = raw.strip_prefix(Self::CTMP_PREFIX) else {
            return Ok(Self::Ollama(name.clone()));
        };
        let (mod_id, model_id) = rest.split_once('/').ok_or_else(|| {
            eyre!("Invalid CTMP model selector `{raw}`: expected `ctmp:<mod-id>/<model-id>`")
        })?;
        ensure!(
            !mod_id.is_empty() && !model_id.is_empty(),
            "Invalid CTMP model selector `{raw}`: expected non-empty mod ID and model ID"
        );
        Ok(Self::Ctmp {
            mod_id: mod_id.to_owned(),
            model_id: model_id.to_owned(),
        })
    }

    pub fn ctmp(mod_id: impl Into<String>, model_id: impl Into<String>) -> Result<Self> {
        let mod_id = mod_id.into();
        let model_id = model_id.into();
        ensure!(
            !mod_id.is_empty() && !mod_id.contains('/'),
            "Invalid CTMP model backend mod ID `{mod_id}`"
        );
        ensure!(
            !model_id.is_empty(),
            "Invalid CTMP model ID for mod `{mod_id}`"
        );
        let selector = Self::Ctmp { mod_id, model_id };
        let _ = selector.to_model_name()?;
        Ok(selector)
    }

    pub fn to_model_name(&self) -> Result<OllamaModelName> {
        match self {
            Self::Ollama(name) => Ok(name.clone()),
            Self::Ctmp { mod_id, model_id } => {
                format!("{}{mod_id}/{model_id}", Self::CTMP_PREFIX).parse()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ollama_and_ctmp_selectors() -> Result<()> {
        let ollama: OllamaModelName = "qwen3:8b".parse()?;
        assert_eq!(
            ChatModelSelector::parse(&ollama)?,
            ChatModelSelector::Ollama(ollama.clone())
        );

        let ctmp = ChatModelSelector::ctmp("teamy-zerogrep", "savant-1.4")?;
        let wire = ctmp.to_model_name()?;
        assert_eq!(wire.as_str(), "ctmp:teamy-zerogrep/savant-1.4");
        assert_eq!(ChatModelSelector::parse(&wire)?, ctmp);

        let nested = ChatModelSelector::ctmp("teamy-llm", "qwen/qwen3.5-9b")?;
        let nested_wire = nested.to_model_name()?;
        assert_eq!(nested_wire.as_str(), "ctmp:teamy-llm/qwen/qwen3.5-9b");
        assert_eq!(ChatModelSelector::parse(&nested_wire)?, nested);

        let bad_missing_slash: OllamaModelName = "ctmp:teamy-zerogrep".parse()?;
        assert!(ChatModelSelector::parse(&bad_missing_slash).is_err());

        let bad_empty_model: OllamaModelName = "ctmp:teamy-zerogrep/".parse()?;
        assert!(ChatModelSelector::parse(&bad_empty_model).is_err());
        Ok(())
    }
}
