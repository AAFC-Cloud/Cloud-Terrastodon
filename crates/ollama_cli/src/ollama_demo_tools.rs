use crate::ollama_demo_tool::OllamaDemoTool;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_ollama::OllamaToolHandler;
use cloud_terrastodon_ollama_types::OllamaToolCall;
use cloud_terrastodon_ollama_types::OllamaToolDefinition;
use eyre::Result;
use eyre::bail;

/// The echo and clock tool handler selected by `ct ollama run --tools`.
pub(crate) struct OllamaDemoTools;

impl OllamaDemoTools {
    const TOOLS: [OllamaDemoTool; 2] = [OllamaDemoTool::Echo, OllamaDemoTool::CurrentTime];
}

impl OllamaToolHandler for OllamaDemoTools {
    fn definitions(&self) -> Result<Vec<OllamaToolDefinition>> {
        Self::TOOLS
            .into_iter()
            .map(OllamaDemoTool::definition)
            .collect()
    }

    fn invoke<'a>(
        &'a self,
        call: &'a OllamaToolCall,
        executor: &'a CloudTerrastodonExecutor,
    ) -> ExecutionFuture<'a, String> {
        Box::pin(async move {
            let name = &call.function.name;
            let Some(tool) = Self::TOOLS
                .into_iter()
                .find(|tool| tool.name() == name.as_str())
            else {
                bail!("Ollama requested an unavailable tool {name}");
            };
            tool.invoke(call, executor).await
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_cache::WorkCache;
    use cloud_terrastodon_execution::AnonymousAuthenticationProvider;
    use cloud_terrastodon_ollama_types::OllamaToolCallFunction;
    use cloud_terrastodon_ollama_types::OllamaToolKind;
    use jiff::ZonedDateTime;
    use std::sync::Arc;
    use teamy_cancellation::CancellationError;
    use teamy_cancellation::CancellationToken;

    fn call(name: &str) -> Result<OllamaToolCall> {
        Ok(OllamaToolCall {
            id: None,
            function: OllamaToolCallFunction {
                index: 0,
                name: name.parse()?,
                arguments: Default::default(),
            },
            kind: Some(OllamaToolKind::Function),
        })
    }

    #[tokio::test]
    async fn dispatches_the_demo_registry_entries() -> Result<()> {
        let cancellation = CancellationToken::new();
        let cancel = cancellation.clone();
        cancellation
            .with_async_scope(async move |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                );
                let tools = OllamaDemoTools;
                let mut echo = call("echo")?;
                let text = "Echo \"this\" back.";
                echo.function.arguments.insert(
                    "text".to_owned(),
                    facet_json::from_str(&facet_json::to_string(text)?)?,
                );
                let echoed = tools.invoke(&echo, &executor).await?;
                assert_eq!(facet_json::from_str::<String>(&echoed)?, text);

                let clock = call("get_current_time")?;
                let time = tools.invoke(&clock, &executor).await?;
                let time = facet_json::from_str::<ZonedDateTime>(&time)?;
                assert_eq!(time.time_zone(), ZonedDateTime::now().time_zone());

                let unknown = call("execute")?;
                assert!(tools.invoke(&unknown, &executor).await.is_err());

                cancel.request_cancel("test cancelled demo invocation");
                let error = tools.invoke(&clock, &executor).await.unwrap_err();
                assert!(error.downcast_ref::<CancellationError>().is_some());
                eyre::Ok(())
            })
            .await
    }
}
