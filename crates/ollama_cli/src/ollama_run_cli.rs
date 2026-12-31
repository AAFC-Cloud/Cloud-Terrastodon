use crate::ollama_demo_tools::OllamaDemoTools;
use crate::ollama_interactive_chat::OllamaInteractiveChat;
use crate::read_ollama_image::read_ollama_images;
use crate::terminal_text::terminal_text;
use cloud_terrastodon_app::CliCommand;
use cloud_terrastodon_app::CliFamilyFuture;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_app::CliPipelineInput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutionFuture;
use cloud_terrastodon_execution::InvocationPlan;
use cloud_terrastodon_execution::ResolvedAuthenticationScope;
use cloud_terrastodon_execution::publish_page;
use cloud_terrastodon_ollama::OllamaConversation;
use cloud_terrastodon_ollama::OllamaModelListRequest;
use cloud_terrastodon_ollama::OllamaToolHandler;
use cloud_terrastodon_ollama::OllamaTurnError;
use cloud_terrastodon_ollama_types::OllamaChatResponse;
use cloud_terrastodon_ollama_types::OllamaMessage;
use cloud_terrastodon_ollama_types::OllamaMessageRole;
use cloud_terrastodon_ollama_types::OllamaModelName;
use cloud_terrastodon_ollama_types::OllamaServerUrl;
use cloud_terrastodon_ollama_types::OllamaStreamToken;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_user_input::InlineTerminal;
use eyre::Result;
use eyre::WrapErr;
use facet::Facet;
use std::io::IsTerminal;
use std::io::Read;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

/// Chat with an installed model.
#[derive(Debug, Clone, Facet)]
pub struct OllamaRunArgs {
    /// Installed model name, optionally including its tag.
    #[facet(figue::positional)]
    pub model: Option<OllamaModelName>,
    /// Loopback Ollama URL. Defaults to http://127.0.0.1:11434.
    #[facet(figue::named)]
    pub host: Option<OllamaServerUrl>,
    /// Send one prompt, or pipe in text. Only an interactive terminal opens chat.
    #[facet(figue::named)]
    pub prompt: Option<String>,
    /// Instructions for the model, separate from the user's message.
    #[facet(figue::named)]
    pub system: Option<String>,
    /// Attach a PNG, JPEG, or WebP image. Repeat for up to four images per message.
    #[facet(figue::named, default)]
    pub image: Vec<PathBuf>,
    /// Let the model call the built-in echo and clock tools.
    #[facet(figue::named, default)]
    pub tools: bool,
    /// Stream response tokens incrementally instead of waiting for the full reply.
    #[facet(figue::named, default)]
    pub stream: bool,
}

impl OllamaRunArgs {
    /// Interactive callers must keep this future pollable through cancellation,
    /// such as by setting `App::automatic_cancellation(false)`.
    pub async fn invoke(mut self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        if self.prompt.is_none() && !std::io::stdin().is_terminal() {
            let prompt = tokio::task::spawn_blocking(|| Self::read_prompt(std::io::stdin().lock()))
                .await??;
            self.prompt = Some(prompt);
        }
        if self.prompt.is_some() {
            if self.stream {
                let mut stdout = std::io::stdout();
                let response = self
                    .reply_with_chunks(executor, |chunk| {
                        if !chunk.message.content.is_empty() {
                            stdout.write_all(terminal_text(&chunk.message.content).as_bytes())?;
                            stdout.flush()?;
                        }
                        Ok(())
                    })
                    .await?;
                return Ok(CliOutput::facet_with_text(response, |_, _, _| Ok(())));
            }
            let response = self.reply(executor).await?;
            return Ok(CliOutput::facet_with_text(
                response,
                |response, writer, _| {
                    writer.write_all(terminal_text(&response.message.content).as_bytes())?;
                    Ok(())
                },
            ));
        }
        eyre::ensure!(
            InlineTerminal::supported() && std::io::stdout().is_terminal(),
            "use --prompt or pipe text to ollama run"
        );
        let model = self
            .model
            .ok_or_else(|| eyre::eyre!("specify an Ollama model name"))?;
        let server = self.host.map_or_else(OllamaServerUrl::local, Ok)?;
        OllamaModelListRequest {
            server: server.clone(),
        }
        .resolve_local_model(&model, executor)
        .await?;
        let images = read_ollama_images(&self.image, executor).await?;
        let mut conversation = OllamaConversation::new(server, model);
        if let Some(system) = self.system {
            conversation.set_system_prompt(system);
        }
        let tools = self
            .tools
            .then_some(&OllamaDemoTools as &dyn OllamaToolHandler);
        OllamaInteractiveChat::new(conversation, images, tools)
            .run(executor)
            .await?;
        Ok(CliOutput::none())
    }

    fn read_prompt(input: impl Read) -> Result<String> {
        const MAX: u64 = 4 * 1024 * 1024;
        let mut prompt = String::new();
        input.take(MAX + 1).read_to_string(&mut prompt)?;
        eyre::ensure!(prompt.len() <= MAX as usize, "Ollama stdin exceeds 4 MiB");
        eyre::ensure!(
            !prompt.trim().is_empty(),
            "empty stdin, supply --prompt or pipe text to ollama run"
        );
        Ok(prompt)
    }

    async fn reply(self, executor: &CloudTerrastodonExecutor) -> Result<OllamaChatResponse> {
        self.reply_with_chunks(executor, |_| Ok(())).await
    }

    async fn reply_stream(
        self,
        executor: &CloudTerrastodonExecutor,
    ) -> Result<Vec<OllamaStreamToken>> {
        let started = Instant::now();
        let mut sequence = 0u64;
        let mut tokens = Vec::new();
        self.reply_with_chunks(executor, |chunk| {
            let thinking = chunk
                .message
                .thinking
                .as_deref()
                .filter(|text| !text.is_empty())
                .map(str::to_owned);
            if !chunk.message.content.is_empty() || thinking.is_some() || chunk.done {
                sequence += 1;
                let token = OllamaStreamToken {
                    sequence,
                    text: chunk.message.content.clone(),
                    thinking,
                    elapsed_ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
                    done: chunk.done,
                };
                publish_page(&[Arc::new(token.clone())])?;
                tokens.push(token);
            }
            Ok(())
        })
        .await?;
        Ok(tokens)
    }

    async fn reply_with_chunks(
        self,
        executor: &CloudTerrastodonExecutor,
        on_chunk: impl FnMut(&OllamaChatResponse) -> Result<()> + Send,
    ) -> Result<OllamaChatResponse> {
        let model = self
            .model
            .ok_or_else(|| eyre::eyre!("specify an Ollama model name"))?;
        let prompt = self
            .prompt
            .ok_or_else(|| eyre::eyre!("supply --prompt or pipe text to ollama run"))?;
        let server = self.host.map_or_else(OllamaServerUrl::local, Ok)?;
        let images = read_ollama_images(&self.image, executor).await?;
        let mut conversation = OllamaConversation::new(server, model);
        let tools = self
            .tools
            .then_some(&OllamaDemoTools as &dyn OllamaToolHandler);
        if let Some(system) = self.system {
            conversation.set_system_prompt(system);
        }
        eyre::ensure!(
            !prompt.trim().is_empty() || !images.is_empty(),
            "provide a prompt or at least one image"
        );
        let mut user = OllamaMessage::new(OllamaMessageRole::User, prompt);
        user.images = images;
        conversation.send(user, executor, tools, on_chunk).await
    }
}

impl CliCommand for OllamaRunArgs {
    fn output_shape(&self) -> &'static facet::Shape {
        if self.stream {
            OllamaStreamToken::SHAPE
        } else {
            String::SHAPE
        }
    }

    fn streams_rows(&self) -> bool {
        self.stream
    }

    fn pipeline_input(&self) -> CliPipelineInput {
        match (&self.model, &self.prompt) {
            (Some(_), Some(_)) => CliPipelineInput::Forbidden,
            (Some(_), None) => CliPipelineInput::required::<String>("prompt"),
            (None, Some(_)) => CliPipelineInput::required::<OllamaModelName>("model"),
            (None, None) => CliPipelineInput::Forbidden,
        }
    }

    fn bind_pipeline_input(&mut self, input: &CliOutput) -> Result<()> {
        if self.model.is_none() && self.prompt.is_some() {
            let peek = input
                .peek_facet()
                .ok_or_else(|| eyre::eyre!("ollama run requires a model name"))?
                .innermost_peek();
            let model = if let Ok(model) = peek.get::<OllamaModelName>() {
                model.clone()
            } else if let Some(text) = peek.as_str() {
                text.parse::<OllamaModelName>()?
            } else {
                eyre::bail!("ollama run requires a model name");
            };
            self.model = Some(model);
            return Ok(());
        }
        eyre::ensure!(
            self.prompt.is_none(),
            "supply either --prompt or pipeline text"
        );
        let value = input
            .peek_facet()
            .and_then(|v| v.innermost_peek().as_str())
            .ok_or_else(|| eyre::eyre!("ollama run requires text"))?;
        eyre::ensure!(
            !value.trim().is_empty(),
            "empty prompt, check the preceding transcript"
        );
        self.prompt = Some(value.to_owned());
        Ok(())
    }

    fn prepare<'a>(
        &'a mut self,
        _executor: &'a CloudTerrastodonExecutor,
    ) -> ExecutionFuture<'a, Option<ResolvedAuthenticationScope>> {
        let has_model = self.model.is_some();
        Box::pin(async move {
            eyre::ensure!(
                has_model,
                "specify an Ollama model name or pipe a model name with --prompt"
            );
            Ok(None)
        })
    }

    fn invocation_plan(&self) -> Option<InvocationPlan> {
        Some(InvocationPlan::for_operation::<Self>(
            &[Effect::Read],
            vec![],
        ))
    }

    fn args_output(&self) -> Option<CliOutput> {
        Some(CliOutput::facet(self.clone()))
    }

    fn invoke<'a>(
        &'a self,
        executor: &'a CloudTerrastodonExecutor,
    ) -> ExecutionFuture<'a, CliOutput> {
        Box::pin(async move {
            if self.stream {
                let tokens = self
                    .clone()
                    .reply_stream(executor)
                    .await
                    .wrap_err(OllamaTurnError)?;
                return Ok(CliOutput::facet(tokens));
            }
            let response = self
                .clone()
                .reply(executor)
                .await
                .wrap_err(OllamaTurnError)?;
            Ok(CliOutput::facet(response.message.content))
        })
    }

    fn invoke_terminal<'a>(
        &'a self,
        executor: &'a CloudTerrastodonExecutor,
    ) -> CliFamilyFuture<'a> {
        Box::pin(self.clone().invoke(executor))
    }
}

cloud_terrastodon_registry::register_thing!(OllamaRunArgs);
cloud_terrastodon_app::register_cli_leaf!(
    OllamaRunArgs,
    agent_review = {
        local_effects: &[Effect::Read],
        requests: &[],
        output_shape: Some(String::SHAPE),
        read_only_usage: None,
        // A model turn must be requested explicitly, including with a bound prompt.
        page_eligible: false,
        pipeline_text_flag: "prompt",
    },
);

#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_cache::WorkCache;
    use cloud_terrastodon_execution::AnonymousAuthenticationProvider;
    use cloud_terrastodon_execution::with_page_handler;
    use std::time::Duration;
    use teamy_cancellation::CancellationToken;
    use tokio::io::AsyncReadExt;
    use tokio::io::AsyncWriteExt;
    use tokio::net::TcpListener;
    use tokio::sync::mpsc;
    use tokio::sync::oneshot;

    async fn read_http_request(stream: &mut tokio::net::TcpStream) -> Result<String> {
        let mut buf = Vec::new();
        let mut chunk = [0u8; 1024];
        loop {
            let n = stream.read(&mut chunk).await?;
            if n == 0 {
                break;
            }
            buf.extend_from_slice(&chunk[..n]);
            if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                let headers = String::from_utf8_lossy(&buf[..pos]);
                let content_length = headers
                    .lines()
                    .find_map(|line| {
                        let (k, v) = line.split_once(':')?;
                        k.eq_ignore_ascii_case("content-length")
                            .then(|| v.trim().parse::<usize>().ok())
                            .flatten()
                    })
                    .unwrap_or(0);
                while buf.len() < pos + 4 + content_length {
                    let n = stream.read(&mut chunk).await?;
                    if n == 0 {
                        break;
                    }
                    buf.extend_from_slice(&chunk[..n]);
                }
                break;
            }
        }
        Ok(String::from_utf8_lossy(&buf).into_owned())
    }

    async fn write_chunk(stream: &mut tokio::net::TcpStream, body: &str) -> Result<()> {
        stream
            .write_all(format!("{:x}\r\n{body}\r\n", body.len()).as_bytes())
            .await?;
        stream.flush().await?;
        Ok(())
    }

    async fn spawn_mock_ollama(
        release_second_chunk: Option<oneshot::Receiver<()>>,
    ) -> Result<(OllamaServerUrl, tokio::task::JoinHandle<Result<()>>)> {
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let addr = listener.local_addr()?;
        let server: OllamaServerUrl = format!("http://{addr}").parse()?;
        let handle = tokio::spawn(async move {
            let mut release = release_second_chunk;
            for _ in 0..2 {
                let (mut stream, _) = listener.accept().await?;
                let req = read_http_request(&mut stream).await?;
                if req.starts_with("GET /api/tags") {
                    let body = r#"{"models":[{"name":"demo:latest","model":"demo:latest","modified_at":"2026-01-01T00:00:00Z","size":10,"digest":"sha256:abc"}]}"#;
                    let response = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    stream.write_all(response.as_bytes()).await?;
                    stream.flush().await?;
                } else if req.starts_with("POST /api/chat") {
                    stream
                        .write_all(
                            b"HTTP/1.1 200 OK\r\nContent-Type: application/x-ndjson\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n",
                        )
                        .await?;
                    write_chunk(
                        &mut stream,
                        "{\"model\":\"demo:latest\",\"created_at\":\"2026-01-01T00:00:00Z\",\"message\":{\"role\":\"assistant\",\"content\":\"The \",\"thinking\":\"plan\"},\"done\":false}\n",
                    )
                    .await?;
                    if let Some(gate) = release.take() {
                        let _ = gate.await;
                    }
                    write_chunk(
                        &mut stream,
                        "{\"model\":\"demo:latest\",\"created_at\":\"2026-01-01T00:00:00Z\",\"message\":{\"role\":\"assistant\",\"content\":\"sky.\"},\"done\":false}\n",
                    )
                    .await?;
                    write_chunk(
                        &mut stream,
                        "{\"model\":\"demo:latest\",\"created_at\":\"2026-01-01T00:00:00Z\",\"message\":{\"role\":\"assistant\",\"content\":\"\"},\"done\":true,\"done_reason\":\"stop\"}\n",
                    )
                    .await?;
                    stream.write_all(b"0\r\n\r\n").await?;
                    stream.flush().await?;
                }
            }
            Ok(())
        });
        Ok((server, handle))
    }

    #[test]
    fn ollama_run_redirected_prompt() -> Result<()> {
        assert_eq!(
            OllamaRunArgs::read_prompt("hello\nworld".as_bytes())?,
            "hello\nworld"
        );
        assert!(OllamaRunArgs::read_prompt("".as_bytes()).is_err());
        Ok(())
    }

    #[tokio::test]
    async fn ollama_run_stream_emits_tokens_incrementally_before_completion() -> Result<()> {
        let (release_tx, release_rx) = oneshot::channel();
        let (server, server_task) = spawn_mock_ollama(Some(release_rx)).await?;
        let mut args = OllamaRunArgs {
            model: None,
            host: Some(server),
            prompt: Some("Why is the sky blue?".to_owned()),
            system: None,
            image: Vec::new(),
            tools: false,
            stream: true,
        };
        assert!(args.streams_rows());
        assert!(args.output_shape().is_shape(OllamaStreamToken::SHAPE));
        let model_name: OllamaModelName = "demo:latest".parse()?;
        args.bind_pipeline_input(&CliOutput::facet(model_name))?;

        let (page_tx, mut page_rx) = mpsc::unbounded_channel();
        CancellationToken::new()
            .with_async_scope(async move |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                );
                let run = with_page_handler(
                    move |rows| {
                        page_tx.send(rows)?;
                        Ok(())
                    },
                    async { <OllamaRunArgs as CliCommand>::invoke(&args, &executor).await },
                );
                let observer = async move {
                    let first_page = tokio::time::timeout(Duration::from_secs(5), page_rx.recv())
                        .await?
                        .ok_or_else(|| eyre::eyre!("missing first streamed token"))?;
                    assert_eq!(first_page.len(), 1);
                    let first: OllamaStreamToken =
                        facet_json::from_str(&facet_json::to_string(&first_page[0])?)?;
                    assert_eq!(first.sequence, 1);
                    assert_eq!(first.text, "The ");
                    assert_eq!(first.thinking.as_deref(), Some("plan"));
                    assert!(!first.done);
                    // Unblock the remaining HTTP chunks only AFTER observing the first token.
                    let _ = release_tx.send(());
                    let mut all = vec![first];
                    while let Some(page) = page_rx.recv().await {
                        for item in page {
                            all.push(facet_json::from_str(&facet_json::to_string(&item)?)?);
                        }
                    }
                    eyre::Ok(all)
                };
                let (output, observed) = tokio::join!(run, observer);
                let output = output?;
                let observed = observed?;
                let returned = output
                    .peek_facet()
                    .ok_or_else(|| eyre::eyre!("missing stream output"))?
                    .get::<Vec<OllamaStreamToken>>()?;
                assert_eq!(observed.len(), 3);
                assert_eq!(returned, &observed);
                assert_eq!(returned[1].text, "sky.");
                assert!(!returned[1].done);
                assert_eq!(returned[2].text, "");
                assert!(returned[2].done);
                eyre::Ok(())
            })
            .await?;
        server_task.await??;
        Ok(())
    }

    #[tokio::test]
    async fn ollama_run_without_stream_stays_scalar_string() -> Result<()> {
        let (server, server_task) = spawn_mock_ollama(None).await?;
        let args = OllamaRunArgs {
            model: Some("demo:latest".parse()?),
            host: Some(server),
            prompt: Some("Why is the sky blue?".to_owned()),
            system: None,
            image: Vec::new(),
            tools: false,
            stream: false,
        };
        assert!(!args.streams_rows());
        assert!(args.output_shape().is_shape(String::SHAPE));

        let (page_tx, mut page_rx) = mpsc::unbounded_channel();
        CancellationToken::new()
            .with_async_scope(async move |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                );
                let output = with_page_handler(
                    move |rows| {
                        page_tx.send(rows)?;
                        Ok(())
                    },
                    async { <OllamaRunArgs as CliCommand>::invoke(&args, &executor).await },
                )
                .await?;
                let text = output
                    .peek_facet()
                    .ok_or_else(|| eyre::eyre!("missing scalar reply"))?
                    .get::<String>()?;
                assert_eq!(text, "The sky.");
                assert!(page_rx.try_recv().is_err());
                eyre::Ok(())
            })
            .await?;
        server_task.await??;
        Ok(())
    }
}
