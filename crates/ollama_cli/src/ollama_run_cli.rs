use crate::ollama_demo_tools::OllamaDemoTools;
use crate::ollama_interactive_chat::OllamaInteractiveChat;
use crate::read_ollama_image::read_ollama_images;
use crate::terminal_text::terminal_text;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_ollama::OllamaConversation;
use cloud_terrastodon_ollama::OllamaModelListRequest;
use cloud_terrastodon_ollama::OllamaToolHandler;
use cloud_terrastodon_ollama_types::OllamaMessage;
use cloud_terrastodon_ollama_types::OllamaMessageRole;
use cloud_terrastodon_ollama_types::OllamaModelName;
use cloud_terrastodon_ollama_types::OllamaServerUrl;
use cloud_terrastodon_user_input::InlineTerminal;
use eyre::Result;
use facet::Facet;
use std::path::PathBuf;

/// Chat with an installed model.
#[derive(Debug, Facet)]
pub struct OllamaRunArgs {
    /// Installed model name, optionally including its tag.
    #[facet(figue::positional)]
    pub model: OllamaModelName,
    /// Loopback Ollama URL. Defaults to http://127.0.0.1:11434.
    #[facet(figue::named)]
    pub host: Option<OllamaServerUrl>,
    /// Send one prompt and return its completed response. Omit for interactive chat.
    #[facet(figue::named)]
    pub prompt: Option<String>,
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
    pub async fn invoke(self, executor: &CloudTerrastodonExecutor) -> Result<CliOutput> {
        eyre::ensure!(
            self.prompt.is_some() || InlineTerminal::supported(),
            "interactive Ollama chat requires terminal input and stderr. Use --prompt for a one-shot response."
        );
        let server = self.host.map_or_else(OllamaServerUrl::local, Ok)?;
        if self.prompt.is_none() {
            OllamaModelListRequest {
                server: server.clone(),
            }
            .resolve_local_model(&self.model, executor)
            .await?;
        }
        let images = read_ollama_images(&self.image, executor).await?;
        let mut conversation = OllamaConversation::new(server, self.model);
        let tools = self
            .tools
            .then_some(&OllamaDemoTools as &dyn OllamaToolHandler);
        let Some(prompt) = self.prompt else {
            OllamaInteractiveChat::new(conversation, images, tools)
                .run(executor)
                .await?;
            return Ok(CliOutput::none());
        };
        eyre::ensure!(
            !prompt.trim().is_empty() || !images.is_empty(),
            "provide a prompt or at least one image"
        );
        let mut user = OllamaMessage::new(OllamaMessageRole::User, prompt);
        user.images = images;
        let response = conversation.send(user, executor, tools, |_| Ok(())).await?;
        Ok(CliOutput::facet_with_text(
            response,
            |response, writer, _| {
                writer.write_all(terminal_text(&response.message.content).as_bytes())?;
                Ok(())
            },
        ))
    }
}
