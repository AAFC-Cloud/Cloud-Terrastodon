use facet::Facet;

/// Runtime model options for [`POST /api/chat`](https://docs.ollama.com/api/chat).
///
/// Mirrors Ollama's `options` object (`num_ctx` and related runner settings).
#[derive(Debug, Clone, Default, Eq, PartialEq, Facet)]
pub struct OllamaChatOptions {
    /// Context window size (`num_ctx`) requested for the Ollama runner.
    #[facet(default, skip_serializing_if = Option::is_none)]
    pub num_ctx: Option<u64>,
}

impl OllamaChatOptions {
    /// Whether no runtime option overrides are configured.
    pub const fn is_empty(&self) -> bool {
        self.num_ctx.is_none()
    }
}

cloud_terrastodon_registry::register_thing!(OllamaChatOptions);

#[cfg(test)]
mod tests {
    use super::OllamaChatOptions;
    use crate::OllamaChatBody;
    use crate::OllamaMessage;
    use crate::OllamaMessageRole;
    use eyre::Result;

    #[test]
    fn omits_options_when_absent_and_serializes_num_ctx_when_present() -> Result<()> {
        let mut body = OllamaChatBody {
            model: "qwen3:8b".parse()?,
            messages: vec![OllamaMessage::new(OllamaMessageRole::User, "hi")],
            stream: true,
            tools: Vec::new(),
            options: None,
        };
        let without = facet_json::to_string(&body)?;
        assert!(!without.contains("\"options\""));
        let decoded: OllamaChatBody = facet_json::from_str(&without)?;
        assert_eq!(decoded.options, None);

        body.options = Some(OllamaChatOptions {
            num_ctx: Some(131_072),
        });
        let with = facet_json::to_string(&body)?;
        assert!(with.contains("\"options\":{\"num_ctx\":131072}"));
        let decoded: OllamaChatBody = facet_json::from_str(&with)?;
        assert_eq!(
            decoded.options,
            Some(OllamaChatOptions {
                num_ctx: Some(131_072),
            })
        );
        Ok(())
    }
}
