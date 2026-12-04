use cloud_terrastodon_ollama_types::OllamaErrorResponse;
use cloud_terrastodon_ollama_types::OllamaModelName;
use std::error::Error;
use std::fmt;

/// The local Ollama runner rejected a prompt that exceeds its context window.
#[derive(Debug)]
pub struct OllamaPromptTooLong {
    model: OllamaModelName,
}

impl OllamaPromptTooLong {
    // The daemon's llama-server length checks use this exact diagnostic.
    // https://github.com/ollama/ollama/blob/main/llm/llama_server.go
    const DAEMON_MESSAGE: &str = "the prompt is longer than the context length currently available to the model; shorten the prompt, adjust the context length in settings, or use a model with a longer context length";

    pub(crate) fn from_response(
        model: &OllamaModelName,
        response: &OllamaErrorResponse,
    ) -> Option<Self> {
        (response.error.trim() == Self::DAEMON_MESSAGE).then(|| Self {
            model: model.clone(),
        })
    }
}

impl fmt::Display for OllamaPromptTooLong {
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            output,
            "Ollama chat for {} failed: {}",
            self.model,
            Self::DAEMON_MESSAGE
        )
    }
}

impl Error for OllamaPromptTooLong {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distinguishes_runner_context_limit_from_unrelated_rejections() {
        let model = "example:latest".parse().unwrap();
        for (message, is_overflow) in [
            (
                "the prompt is longer than the context length currently available to the model; shorten the prompt, adjust the context length in settings, or use a model with a longer context length",
                true,
            ),
            ("the input length exceeds the context length", false),
            ("unexpected context length", false),
            (
                "invalid request: the input length exceeds the context length",
                false,
            ),
        ] {
            let response = OllamaErrorResponse {
                error: message.to_owned(),
                signin_url: None,
            };
            let overflow = OllamaPromptTooLong::from_response(&model, &response);
            assert_eq!(overflow.is_some(), is_overflow);
            if let Some(overflow) = overflow {
                assert_eq!(
                    overflow.to_string(),
                    format!("Ollama chat for {model} failed: {message}")
                );
            }
        }
    }
}
