#![allow(
    deprecated,
    reason = "Facet generates reflection for the legacy wire license field"
)]

use crate::OllamaMessage;
use crate::OllamaModelCapability;
use crate::OllamaModelDetails;
use crate::OllamaModelManifestSummary;
use crate::OllamaModelName;
use crate::OllamaModelTensor;
use crate::OllamaModelThinking;
use crate::OllamaRemoteHostUrl;
use arbitrary::Arbitrary;
use cloud_terrastodon_azure_types::ArbitraryJson;
use facet::Facet;
use jiff::Timestamp;
use std::collections::BTreeMap;

/// Metadata from [POST /api/show](https://docs.ollama.com/api-reference/show-model-details) without verbose tensors.
///
/// [Ollama's response schema](https://github.com/ollama/ollama/blob/d0e848237/api/types.go)
/// defines the additional renderer and manifest metadata retained for inspection.
#[derive(Debug, Default, Clone, Arbitrary, Facet)]
#[cfg_attr(debug_assertions, facet(deny_unknown_fields))]
pub struct OllamaModelShowResponse {
    #[facet(default)]
    pub details: Option<OllamaModelDetails>,
    /// Saved Modelfile parameters, one name and value per line.
    #[facet(default)]
    pub parameters: Option<String>,
    /// Model architecture, tokenizer, and other format-specific metadata.
    pub model_info: BTreeMap<String, ArbitraryJson>,
    #[facet(default)]
    pub capabilities: Vec<OllamaModelCapability>,
    #[facet(default)]
    pub thinking: Option<OllamaModelThinking>,
    #[deprecated(note = "Use licenses for the individual license layers")]
    #[facet(default)]
    pub license: Option<String>,
    #[facet(default)]
    pub licenses: Vec<String>,
    #[facet(default)]
    pub modelfile: Option<String>,
    #[facet(default)]
    pub template: Option<String>,
    #[facet(default)]
    pub system: Option<String>,
    #[facet(default)]
    pub renderer: Option<String>,
    #[facet(default)]
    pub parser: Option<String>,
    #[facet(default)]
    pub template_source: Option<String>,
    #[facet(default)]
    pub messages: Vec<OllamaMessage>,
    #[facet(default)]
    pub remote_model: Option<OllamaModelName>,
    #[facet(default)]
    pub remote_host: Option<OllamaRemoteHostUrl>,
    /// Format-specific vision projector metadata.
    #[facet(default)]
    pub projector_info: BTreeMap<String, ArbitraryJson>,
    #[facet(default)]
    pub tensors: Vec<OllamaModelTensor>,
    #[facet(default)]
    pub voices: Vec<String>,
    #[facet(default)]
    pub manifests: Vec<OllamaModelManifestSummary>,
    #[facet(default)]
    pub modified_at: Option<Timestamp>,
    #[facet(default)]
    pub requires: Option<String>,
}

impl OllamaModelShowResponse {
    /// The installed model's architecture limit, when available.
    pub fn maximum_context(&self) -> Option<u64> {
        let details = self.details.as_ref();
        if let Some(length) = details
            .and_then(|details| details.context_length)
            .filter(|&n| n > 0)
        {
            return Some(length);
        }
        let architecture: Option<String> = self
            .model_info
            .get("general.architecture")
            .and_then(|value| facet_json::from_str(value.as_ref()).ok());
        let architecture = architecture
            .as_deref()
            .or_else(|| details.map(|details| details.family.as_str()))?;
        self.model_info
            .get(&format!("{architecture}.context_length"))
            .and_then(|value| facet_json::from_str::<u64>(value.as_ref()).ok())
            .filter(|&n| n > 0)
    }

    /// The saved Modelfile override. The daemon default is absent from this response.
    pub fn configured_context(&self) -> Option<u64> {
        self.parameters.as_deref()?.lines().find_map(|line| {
            let mut fields = line.split_whitespace();
            if fields.next()? != "num_ctx" {
                return None;
            }
            let value = fields.next()?;
            if let Ok(length) = value.parse::<u64>() {
                return (length > 0).then_some(length);
            }
            // Ollama may write large Modelfile parameter values in scientific notation.
            if !value.contains(['e', 'E']) {
                return None;
            }
            let length = value.parse::<f64>().ok()?;
            // The exclusive upper bound rounds to 2^64 in f64.
            if length.is_finite()
                && length > 0.0
                && length.fract() == 0.0
                && length < u64::MAX as f64
            {
                Some(length as u64)
            } else {
                None
            }
        })
    }
}

cloud_terrastodon_registry::register_thing!(OllamaModelShowResponse);
cloud_terrastodon_registry::register_arbitrary!(OllamaModelShowResponse);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn context_metadata_distinguishes_the_architecture_limit_from_the_saved_override()
    -> eyre::Result<()> {
        let mut metadata = OllamaModelShowResponse {
            parameters: Some("stop             \"num_ctx 2\"\nnum_ctx          32768".to_owned()),
            model_info: BTreeMap::from([
                (
                    "general.architecture".to_owned(),
                    ArbitraryJson::from_text("example"),
                ),
                (
                    "example.context_length".to_owned(),
                    ArbitraryJson::try_from_facet(&131_072u64)?,
                ),
            ]),
            ..Default::default()
        };
        assert_eq!(metadata.maximum_context(), Some(131_072));
        assert_eq!(metadata.configured_context(), Some(32_768));
        metadata.parameters = Some("stop             \"num_ctx 2\"".to_owned());
        assert_eq!(metadata.configured_context(), None);
        metadata.parameters = Some("num_ctx          1.048576e+06".to_owned());
        assert_eq!(metadata.configured_context(), Some(1_048_576));
        for invalid in ["1.5e+00", "1e+20", "1e+999", "-1e+06", "0"] {
            metadata.parameters = Some(format!("num_ctx          {invalid}"));
            assert_eq!(metadata.configured_context(), None);
        }
        Ok(())
    }
}
