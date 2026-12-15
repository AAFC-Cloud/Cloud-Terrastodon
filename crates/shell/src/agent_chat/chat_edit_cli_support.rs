use crate::agent_chat::ChatContextDraft;
use crate::agent_chat::ChatContextDraftId;
use crate::agent_chat::ChatDraft;
use crate::agent_chat::ChatMessageId;
use crate::agent_chat::ChatSnapshot;
use cloud_terrastodon_ollama_types::OllamaImage;
use eyre::Result;
use eyre::WrapErr;
use std::path::PathBuf;

pub fn load_images(paths: &[PathBuf]) -> Result<Vec<OllamaImage>> {
    paths
        .iter()
        .map(|path| {
            let bytes = std::fs::read(path)
                .wrap_err_with(|| format!("Reading image {}", path.display()))?;
            OllamaImage::from_bytes(&bytes)
        })
        .collect()
}

pub fn draft(snapshot: &ChatSnapshot, id: ChatMessageId) -> Result<&ChatDraft> {
    snapshot
        .draft(id)
        .ok_or_else(|| eyre::eyre!("Unknown draft {id}"))
}

pub fn context_draft(snapshot: &ChatSnapshot, id: ChatContextDraftId) -> Result<&ChatContextDraft> {
    snapshot
        .context_draft(id)
        .ok_or_else(|| eyre::eyre!("Unknown context draft {id}"))
}
