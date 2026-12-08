use crate::ollama_current_time_request::OllamaCurrentTimeRequest;
use crate::ollama_echo_input::OllamaEchoInput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_ollama_types::OllamaToolCall;
use cloud_terrastodon_ollama_types::OllamaToolDefinition;
use cloud_terrastodon_ollama_types::OllamaToolFunctionDefinition;
use cloud_terrastodon_ollama_types::OllamaToolKind;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::ReceiverMode;
use cloud_terrastodon_registry::RuntimeValue;
use cloud_terrastodon_registry::known_thing_for_shape;
use cloud_terrastodon_registry_execution::Function;
use cloud_terrastodon_registry_execution::FunctionInvocation;
use eyre::OptionExt;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;

/// The registry entries offered by the terminal's demonstration tool handler.
#[derive(Clone, Copy)]
pub(super) enum OllamaDemoTool {
    Echo,
    CurrentTime,
}

impl OllamaDemoTool {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Echo => "echo",
            Self::CurrentTime => "get_current_time",
        }
    }

    pub(super) fn definition(self) -> Result<OllamaToolDefinition> {
        let (description, parameters) = match self {
            Self::Echo => (
                "Return the supplied text unchanged.",
                r#"{"type":"object","properties":{"text":{"type":"string","description":"Text to echo."}},"required":["text"],"additionalProperties":false}"#,
            ),
            Self::CurrentTime => (
                "Get the current date and time in the host's time zone.",
                r#"{"type":"object","properties":{},"additionalProperties":false}"#,
            ),
        };
        Ok(OllamaToolDefinition {
            kind: OllamaToolKind::Function,
            function: OllamaToolFunctionDefinition {
                name: self.name().parse()?,
                description: description.to_owned(),
                parameters: facet_json::from_str(parameters)?,
            },
        })
    }

    fn function(self) -> Function {
        match self {
            Self::Echo => Function::Pure(OllamaEchoInput::REGISTERED_ECHO),
            Self::CurrentTime => OllamaCurrentTimeRequest::REGISTERED_EXECUTABLE_REQUEST,
        }
    }

    pub(super) async fn invoke(
        self,
        call: &OllamaToolCall,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<String> {
        let function = self.function();
        ensure!(
            function.receiver_mode == ReceiverMode::ByValue
                && matches!(function.effects(), [] | [Effect::Read]),
            "the {} registry entry is ineligible for model invocation",
            self.name(),
        );
        // Facet can coerce scalar values into strings. The echo tool advertises
        // and accepts a JSON string specifically.
        if matches!(self, Self::Echo) {
            ensure!(
                call.function
                    .arguments
                    .get("text")
                    .is_some_and(|value| value.as_ref().trim_start().starts_with('"')),
                "Ollama echo requires a string argument named text"
            );
        }
        let input = {
            let arguments = facet_json::to_string(&call.function.arguments)?;
            let input = RuntimeValue::build_with(function.input_shape, |partial| {
                Ok(facet_json::from_str_into(&arguments, partial)?)
            })
            .wrap_err_with(|| format!("invalid arguments for Ollama tool {}", self.name()))?;
            known_thing_for_shape(function.input_shape)
                .ok_or_eyre("Ollama tool input was not registered")?
                .runtime_into_boxed(input)?
        };
        executor.cancellation().bail_if_cancelled()?;
        let output = match function.invoke_value_boxed(input, executor)? {
            FunctionInvocation::Ready(output) => output,
            FunctionInvocation::Pending(future) => future.await?,
        };
        executor.cancellation().bail_if_cancelled()?;
        let output = (function.output_to_runtime)(output)?;
        Ok(facet_json::peek_to_string(output.peek())?)
    }
}
