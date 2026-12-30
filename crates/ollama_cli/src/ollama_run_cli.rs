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
use cloud_terrastodon_ollama::OllamaConversation;
use cloud_terrastodon_ollama::OllamaModelListRequest;
use cloud_terrastodon_ollama::OllamaToolHandler;
use cloud_terrastodon_ollama::OllamaTurnError;
use cloud_terrastodon_ollama_types::OllamaChatResponse;
use cloud_terrastodon_ollama_types::OllamaMessage;
use cloud_terrastodon_ollama_types::OllamaMessageRole;
use cloud_terrastodon_ollama_types::OllamaModelName;
use cloud_terrastodon_ollama_types::OllamaServerUrl;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_user_input::InlineTerminal;
use eyre::Result;
use eyre::WrapErr;
use facet::Facet;
use std::io::IsTerminal;
use std::io::Read;
use std::path::PathBuf;

/// Chat with an installed model.
#[derive(Debug, Clone, Facet)]
pub struct OllamaRunArgs {
    /// Installed model name, optionally including its tag.
    #[facet(figue::positional)]
    pub model: OllamaModelName,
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
        let server = self.host.map_or_else(OllamaServerUrl::local, Ok)?;
        OllamaModelListRequest {
            server: server.clone(),
        }
        .resolve_local_model(&self.model, executor)
        .await?;
        let images = read_ollama_images(&self.image, executor).await?;
        let mut conversation = OllamaConversation::new(server, self.model);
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
        let prompt = self
            .prompt
            .ok_or_else(|| eyre::eyre!("supply --prompt or pipe text to ollama run"))?;
        let server = self.host.map_or_else(OllamaServerUrl::local, Ok)?;
        let images = read_ollama_images(&self.image, executor).await?;
        let mut conversation = OllamaConversation::new(server, self.model);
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
        conversation.send(user, executor, tools, |_| Ok(())).await
    }
}

impl CliCommand for OllamaRunArgs {
    fn output_shape(&self) -> &'static facet::Shape {
        String::SHAPE
    }

    fn pipeline_input(&self) -> CliPipelineInput {
        if self.prompt.is_some() {
            CliPipelineInput::Forbidden
        } else {
            CliPipelineInput::required::<String>("prompt")
        }
    }

    fn bind_pipeline_input(&mut self, input: &CliOutput) -> Result<()> {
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

#[test]
fn ollama_run_redirected_prompt() -> Result<()> {
    assert_eq!(
        OllamaRunArgs::read_prompt("hello\nworld".as_bytes())?,
        "hello\nworld"
    );
    assert!(OllamaRunArgs::read_prompt("".as_bytes()).is_err());
    Ok(())
}
