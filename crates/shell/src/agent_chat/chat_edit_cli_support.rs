use crate::agent_chat::ChatContextDraft;
use crate::agent_chat::ChatContextDraftId;
use crate::agent_chat::ChatDraft;
use crate::agent_chat::ChatMessageId;
use crate::agent_chat::ChatSnapshot;
use cloud_terrastodon_execution::CallerPrincipal;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::OperationAuthorizationDecisionRequest;
use cloud_terrastodon_execution::ResourceCapabilityRight;
use cloud_terrastodon_execution::ResourceDescriptor;
use cloud_terrastodon_execution::ResourceKind;
use cloud_terrastodon_ollama_types::OllamaImage;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::TransitiveActionSubspaceSnapshot;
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

/// Resolve paths lexically so even a missing file needs authorization before any filesystem probe.
pub(super) async fn authorized_paths(
    paths: &[PathBuf],
    executor: Option<&CloudTerrastodonExecutor>,
    caller: &CallerPrincipal,
) -> Result<Vec<PathBuf>> {
    if paths.is_empty() {
        return Ok(Vec::new());
    }
    let paths = paths
        .iter()
        .map(std::path::absolute)
        .collect::<std::io::Result<Vec<_>>>()?;
    let Some(executor) = executor else {
        eyre::ensure!(
            caller.is_human(),
            "File read requires an authenticated executor"
        );
        return Ok(paths);
    };
    let operation = "agent.chat.file.read";
    let resources = paths
        .iter()
        .map(|path| {
            eyre::Ok(ResourceDescriptor {
                kind: ResourceKind::LiveFileHandle,
                id: path
                    .to_str()
                    .ok_or_else(|| eyre::eyre!("Non-UTF8 file identity"))?
                    .to_owned(),
                owner: CallerPrincipal::Human,
                live_handle_id: None,
                generation: 0,
                rights: vec![ResourceCapabilityRight::Read],
                required_rights: vec![ResourceCapabilityRight::Read],
                revoked: false,
                label: None,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let request = OperationAuthorizationDecisionRequest {
        caller: Some(executor.caller().clone()),
        origin: executor.origin(),
        scope_context: executor.scope_context().clone(),
        resources,
        operation: operation.into(),
        argument_shapes: Vec::new(),
        canonical_arguments: None,
        presented_arguments: None,
        argument_provenance: Default::default(),
        pipeline_input: None,
        parent_permit: None,
        subspace_snapshot: Some(TransitiveActionSubspaceSnapshot {
            operation: operation.into(),
            subspace: "default".into(),
            direct_effects: vec![Effect::Read],
            children: Vec::new(),
        }),
    };
    executor.evaluate_authorization_request(&request).await?;
    Ok(paths)
}

#[tokio::test]
async fn unauthorized_files_fail_before_chat_or_file_lookup() -> Result<()> {
    use crate::AgentApprovalStore;
    use crate::AgentChatThreadId;
    use crate::agent_chat::AgentChatContextImportArgs;
    use crate::agent_chat::AgentChatDraftEditArgs;
    use cloud_terrastodon_cache::WorkCache;
    use cloud_terrastodon_execution::AnonymousAuthenticationProvider;
    use std::sync::Arc;
    use teamy_cancellation::CancellationToken;
    CancellationToken::new()
        .with_async_scope(async |scope| {
            let dir = tempfile::tempdir()?;
            let rules = AgentApprovalStore::new(dir.path().into());
            let chat_id = AgentChatThreadId::new();
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope,
            )
            .with_caller(CallerPrincipal::AgentChat {
                chat_id: chat_id.to_string(),
            });
            let path = dir.path().join("absent");
            let edit = AgentChatDraftEditArgs {
                chat_id,
                draft_id: Default::default(),
                text: None,
                image: vec![path.clone()],
                clear_images: false,
                wait: false,
                expected_revision: None,
            };
            let import = AgentChatContextImportArgs { chat_id, path };
            for result in [
                edit.invoke(&rules, executor.origin(), Some(&executor))
                    .await,
                import
                    .invoke(&rules, executor.origin(), Some(&executor))
                    .await,
            ] {
                let error = result.err().unwrap().to_string();
                assert!(error.contains("Missing authorization"), "{error}");
            }
            eyre::Ok(())
        })
        .await
}
