use crate::AgentApprovalStore;
use crate::FileOpenMode;
use crate::agent_chat::ChatContextDraft;
use crate::agent_chat::ChatContextDraftId;
use crate::agent_chat::ChatDraft;
use crate::agent_chat::ChatMessageId;
use crate::agent_chat::ChatSnapshot;
use crate::file_open_target::FileOpenTarget;
use cloud_terrastodon_execution::CallerPrincipal;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::OperationAuthorizationDecisionRequest;
use cloud_terrastodon_execution::ResourceCapabilityRight;
use cloud_terrastodon_ollama_types::OllamaImage;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::TransitiveActionSubspaceSnapshot;
use eyre::Result;
use eyre::WrapErr;
use std::fs::File;
use std::io::Read;
use std::path::PathBuf;

pub(super) fn load_images(files: Vec<File>) -> Result<Vec<OllamaImage>> {
    files
        .into_iter()
        .map(|mut file| {
            let mut bytes = Vec::new();
            file.read_to_end(&mut bytes)
                .wrap_err("Reading draft image")?;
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

/// Pin all files before asking for authority. Consumers only receive handles
/// whose identity still matches the reviewed descriptor after authorization.
pub(super) async fn authorized_paths(
    paths: &[PathBuf],
    executor: Option<&CloudTerrastodonExecutor>,
    caller: &CallerPrincipal,
    rules: &AgentApprovalStore,
) -> Result<Vec<File>> {
    if paths.is_empty() {
        return Ok(Vec::new());
    }
    eyre::ensure!(
        caller.is_human()
            || executor.is_some_and(CloudTerrastodonExecutor::has_authorization_policies),
        "Missing authorization for agent file read"
    );
    let targets = paths
        .iter()
        .map(|path| {
            let absolute;
            let path = if caller.is_human() && path.is_relative() {
                absolute = std::env::current_dir()?.join(path);
                &absolute
            } else {
                path
            };
            FileOpenTarget::pin(path, FileOpenMode::Read, rules.directory())
                .wrap_err_with(|| format!("Pinning chat file `{}`", path.display()))
        })
        .collect::<Result<Vec<_>>>()?;
    if let Some(executor) = executor {
        authorize_reads(&targets, executor).await?;
    }
    targets
        .iter()
        .map(|target| target.open(rules.directory()))
        .collect()
}

async fn authorize_reads(
    targets: &[FileOpenTarget],
    executor: &CloudTerrastodonExecutor,
) -> Result<()> {
    let operation = "agent.chat.file.read";
    let resources = targets
        .iter()
        .map(|target| {
            let mut descriptor = target.descriptor()?;
            descriptor.required_rights = vec![ResourceCapabilityRight::Read];
            eyre::Ok(descriptor)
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
    Ok(())
}

#[tokio::test]
async fn unauthorized_files_fail_before_chat_or_file_lookup() -> Result<()> {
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
