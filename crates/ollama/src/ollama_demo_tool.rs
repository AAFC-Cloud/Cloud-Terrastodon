use crate::ollama_current_time_request::OllamaCurrentTimeRequest;
use crate::ollama_echo_input::OllamaEchoInput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_ollama_types::OllamaMessage;
use cloud_terrastodon_ollama_types::OllamaMessageRole;
use cloud_terrastodon_ollama_types::OllamaToolCall;
use cloud_terrastodon_ollama_types::OllamaToolDefinition;
use cloud_terrastodon_ollama_types::OllamaToolFunctionDefinition;
use cloud_terrastodon_ollama_types::OllamaToolKind;
use cloud_terrastodon_ollama_types::OllamaToolName;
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

/// Only these exact registry entries can be invoked by an Ollama conversation.
#[derive(Clone, Copy)]
pub(crate) enum OllamaDemoTool {
    Echo,
    CurrentTime,
}

impl OllamaDemoTool {
    pub const ALL: [Self; 2] = [Self::Echo, Self::CurrentTime];

    pub fn find(name: &OllamaToolName) -> Result<Self> {
        Self::ALL
            .into_iter()
            .find(|tool| tool.name() == name.as_str())
            .ok_or_else(|| eyre::eyre!("Ollama requested an unavailable tool {name}"))
    }

    fn name(self) -> &'static str {
        match self {
            Self::Echo => "echo",
            Self::CurrentTime => "get_current_time",
        }
    }

    pub fn definition(self) -> Result<OllamaToolDefinition> {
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

    pub async fn invoke(
        self,
        call: &OllamaToolCall,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<OllamaMessage> {
        let function = self.function();
        ensure!(
            function.receiver_mode == ReceiverMode::ByValue
                && matches!(function.effects, [] | [Effect::Read]),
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
        let mut message = OllamaMessage::new(
            OllamaMessageRole::Tool,
            facet_json::peek_to_string(output.peek())?,
        );
        message.tool_name = Some(call.function.name.clone());
        message.tool_call_id = call.id.clone();
        Ok(message)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_cache::WorkCache;
    use cloud_terrastodon_execution::AnonymousAuthenticationProvider;
    use cloud_terrastodon_ollama_types::OllamaToolCallFunction;
    use jiff::ZonedDateTime;
    use std::sync::Arc;
    use teamy_cancellation::CancellationError;
    use teamy_cancellation::CancellationToken;

    fn call(name: &str, id: &str) -> Result<OllamaToolCall> {
        Ok(OllamaToolCall {
            id: Some(id.to_owned()),
            function: OllamaToolCallFunction {
                index: 0,
                name: name.parse()?,
                arguments: Default::default(),
            },
            kind: Some(OllamaToolKind::Function),
        })
    }

    #[tokio::test]
    async fn invokes_admitted_tools_and_preserves_the_call_identity() -> Result<()> {
        let cancellation = CancellationToken::new();
        let cancel = cancellation.clone();
        cancellation
            .with_async_scope(async move |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                );
                let mut echo = call("echo", "call-echo")?;
                let text = "Echo \"this\" back.";
                echo.function.arguments.insert(
                    "text".to_owned(),
                    facet_json::from_str(&facet_json::to_string(text)?)?,
                );
                let reply = OllamaDemoTool::find(&echo.function.name)?
                    .invoke(&echo, &executor)
                    .await?;
                assert_eq!(reply.role, OllamaMessageRole::Tool);
                assert_eq!(reply.tool_name.as_ref(), Some(&echo.function.name));
                assert_eq!(reply.tool_call_id, echo.id);
                assert_eq!(facet_json::from_str::<String>(&reply.content)?, text);

                // A registry operation label does not grant a model access to
                // the full catalog, even when a named tool uses that operation.
                assert!(OllamaDemoTool::find(&"execute".parse()?).is_err());

                let clock = call("get_current_time", "call-clock")?;
                let tool = OllamaDemoTool::find(&clock.function.name)?;
                let reply = tool.invoke(&clock, &executor).await?;
                let time: ZonedDateTime = facet_json::from_str(&reply.content)?;
                assert_eq!(reply.tool_call_id, clock.id);
                assert_eq!(time.time_zone(), ZonedDateTime::now().time_zone());

                cancel.request_cancel("test cancelled tool invocation");
                let error = tool.invoke(&clock, &executor).await.unwrap_err();
                assert!(error.downcast_ref::<CancellationError>().is_some());
                eyre::Ok(())
            })
            .await
    }
}
