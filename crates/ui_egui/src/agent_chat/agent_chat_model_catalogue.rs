use super::agent_chat_model_load::AgentChatModelLoad;
use super::agent_chat_model_load_outcome::AgentChatModelLoadOutcome;
use super::agent_chat_ollama_load_status::AgentChatOllamaLoadStatus;
use crate::capture_gui_failure::capture_gui_failure;
use crate::gui_work_cache::GuiWorkCache;
use cloud_terrastodon_command::app_work::AppWorkTracker;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ConcurrentIteratorExt;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_ollama::OllamaModelListRequest;
use cloud_terrastodon_ollama::OllamaModelShowRequest;
use cloud_terrastodon_ollama::OllamaRunningModelListRequest;
use cloud_terrastodon_ollama::OllamaServerStartRequest;
use cloud_terrastodon_ollama::ollama_connection_refused;
use cloud_terrastodon_ollama_types::OllamaModel;
use cloud_terrastodon_ollama_types::OllamaModelName;
use cloud_terrastodon_ollama_types::OllamaRunningModelListResponse;
use cloud_terrastodon_ollama_types::OllamaServerUrl;
use cloud_terrastodon_shell::agent_chat::ChatModelEntry;
use cloud_terrastodon_shell::agent_chat::ChatModelRegistry;
use cloud_terrastodon_shell::agent_chat::ChatModelSource;
use eframe::egui::Context;
use eyre::Result;
use std::collections::HashMap;
use teamy_cancellation::CancellationToken;
use teamy_tracing::DiagnosticReport;
use tokio::runtime::Handle;
use tokio::sync::oneshot;
use tokio::sync::oneshot::error::TryRecvError;
use tracing::debug;

type ModelContextByRunner = HashMap<(OllamaModelName, Option<String>), (Option<u64>, Option<u64>)>;

/// Window-local unified chat models across Ollama and active CTMP v3 model providers,
/// with at most one refresh in progress.
#[derive(Default)]
pub(super) struct AgentChatModelCatalogue {
    pub server: Option<OllamaServerUrl>,
    pub models: Vec<ChatModelEntry>,
    pub error: Option<(AgentChatModelLoad, DiagnosticReport)>,
    pub ctmp_errors: Vec<(String, DiagnosticReport)>,
    running_models: OllamaRunningModelListResponse,
    // Model maximum followed by the optional saved Modelfile context (Ollama only).
    contexts: Option<ModelContextByRunner>,
    pending_contexts: Option<(
        CancellationToken,
        oneshot::Receiver<Result<ModelContextByRunner>>,
    )>,
    pending: Option<(
        AgentChatModelLoad,
        oneshot::Receiver<AgentChatModelLoadOutcome>,
    )>,
    requested: bool,
    refresh_contexts: bool,
    offline: bool,
}

impl AgentChatModelCatalogue {
    pub fn was_requested(&self) -> bool {
        self.requested
    }

    pub fn pending_action(&self) -> Option<AgentChatModelLoad> {
        self.pending.as_ref().map(|(action, _)| *action)
    }

    pub fn is_loading(&self) -> bool {
        self.pending.is_some()
    }

    pub fn is_offline(&self) -> bool {
        self.offline
    }

    pub fn record_failure(&mut self, action: AgentChatModelLoad, error: eyre::Report) {
        if action != AgentChatModelLoad::StartServer && ollama_connection_refused(&error) {
            self.offline = true;
            self.models
                .retain(|entry| !matches!(entry.source, ChatModelSource::Ollama));
            self.running_models = OllamaRunningModelListResponse::default();
            self.error = None;
        } else {
            self.offline &= action == AgentChatModelLoad::StartServer;
            self.error = Some((action, capture_gui_failure(error, action.failure())));
        }
    }

    pub(super) fn loaded_context_length(&self, model: &ChatModelEntry) -> Option<u64> {
        model
            .loaded_context
            .or_else(|| self.running_models.context_length(&model.selector))
    }

    pub(super) fn model_maximum_context(&self, model: &ChatModelEntry) -> Option<u64> {
        model.model_maximum_context.or_else(|| {
            let ollama = model.ollama_model.as_ref()?;
            self.contexts.as_ref()?.get(&Self::ollama_key(ollama))?.0
        })
    }

    pub(super) fn configured_context_length(&self, model: &ChatModelEntry) -> Option<u64> {
        let ollama = model.ollama_model.as_ref()?;
        self.contexts.as_ref()?.get(&Self::ollama_key(ollama))?.1
    }

    fn ollama_key(model: &OllamaModel) -> (OllamaModelName, Option<String>) {
        (
            model.name.clone(),
            model
                .details
                .as_ref()
                .and_then(|details| details.runner.clone()),
        )
    }

    /// Fetch Ollama metadata when the Models view is visited, independently of the picker.
    pub(super) fn load_contexts(
        &mut self,
        executor: &CloudTerrastodonExecutor,
        cache: &GuiWorkCache,
        tracker: &AppWorkTracker,
        ctx: &Context,
    ) -> Result<()> {
        if self.contexts.is_some() || self.pending_contexts.is_some() || self.is_loading() {
            return Ok(());
        }
        let models: Vec<_> = self
            .models
            .iter()
            .filter_map(|entry| entry.ollama_model.as_ref())
            .filter(|model| model.remote_host.is_none() && model.remote_model.is_none())
            .map(Self::ollama_key)
            .collect();
        let Some(server) = self.server.clone().filter(|_| !models.is_empty()) else {
            return Ok(());
        };
        let (send, pending) = oneshot::channel();
        let job_executor = executor.clone();
        let cache = cache.clone();
        let ctx = ctx.clone();
        let refresh = self.refresh_contexts;
        let cancellation = tracker.spawn_cancellable(
            executor.cancellation(),
            &Handle::current(),
            "Reading Ollama model context metadata".to_owned(),
            async move |scope| {
                let executor =
                    cache.job_executor(&job_executor.with_cancellation_scope(scope))?;
                let result = models
                    .into_iter()
                    .map_concurrent(&executor, 4.try_into()?, async |child, key| {
                        let result = OllamaModelShowRequest {
                            server: server.clone(),
                            model: key.0.clone(),
                            runner: key.1.clone(),
                        }
                        .execute(&child)
                        .with_invalidation(refresh)
                        .await;
                        let contexts = match result {
                            Ok(metadata) => Some((
                                key,
                                (metadata.maximum_context(), metadata.configured_context()),
                            )),
                            Err(error) => {
                                debug!(model = %key.0, %error, "Could not read Ollama model metadata");
                                None
                            }
                        };
                        eyre::Ok(contexts)
                    })
                    .await
                    .map(|models| models.into_iter().flatten().collect());
                let _ = send.send(result);
                ctx.request_repaint();
                Ok(())
            },
        )?;
        self.pending_contexts = Some((cancellation, pending));
        Ok(())
    }

    pub fn load(
        &mut self,
        executor: &CloudTerrastodonExecutor,
        cache: &GuiWorkCache,
        tracker: &AppWorkTracker,
        ctx: &Context,
        action: AgentChatModelLoad,
    ) -> Result<()> {
        if self.pending.is_some() {
            return Ok(());
        }
        self.requested = true;
        let server = OllamaServerUrl::local()?;
        self.server = Some(server.clone());
        let (send, pending) = oneshot::channel();
        let job_executor = executor.clone();
        let cache = cache.clone();
        let ctx = ctx.clone();
        let refresh = action != AgentChatModelLoad::Initial;
        tracker.spawn(
            executor.cancellation(),
            &Handle::current(),
            action.label().to_owned(),
            async move |scope| {
                let executor =
                    cache.job_executor(&job_executor.with_cancellation_scope(scope))?;
                // Preserve complete-all discovery across Ollama and active CTMP
                // model-backend mods by capturing per-provider errors as data.
                let (ollama, ctmp) = executor
                    .join2(
                        async |child| {
                            let result = async {
                                if action == AgentChatModelLoad::StartServer {
                                    OllamaServerStartRequest.execute(&child).await?;
                                }
                                child
                                    .join2(
                                        async |grandchild| {
                                            OllamaModelListRequest {
                                                server: server.clone(),
                                            }
                                            .execute(&grandchild)
                                            .with_invalidation(refresh)
                                            .await
                                        },
                                        async |grandchild| {
                                            let runners = OllamaRunningModelListRequest {
                                                server: server.clone(),
                                            }
                                            .execute(&grandchild)
                                            .await;
                                            eyre::Ok(runners.unwrap_or_else(|error| {
                                                debug!(%error, "Could not read Ollama runner context");
                                                OllamaRunningModelListResponse::default()
                                            }))
                                        },
                                    )
                                    .await
                            }
                            .await;
                            let status = match result {
                                Ok((models, running_models)) => {
                                    AgentChatOllamaLoadStatus::Loaded(models, running_models)
                                }
                                Err(error)
                                    if action != AgentChatModelLoad::StartServer
                                        && ollama_connection_refused(&error) =>
                                {
                                    AgentChatOllamaLoadStatus::Offline
                                }
                                Err(error) => {
                                    // Capture inside the `background_work` span so the error
                                    // is correlated with this job's logs as well as the main Logs view.
                                    AgentChatOllamaLoadStatus::Failed(capture_gui_failure(
                                        error,
                                        action.failure(),
                                    ))
                                }
                            };
                            eyre::Ok(status)
                        },
                        async |child| {
                            let result =
                                ChatModelRegistry::list_ctmp_models(&child, refresh).await;
                            let parsed = match result {
                                Ok(inventory) => {
                                    let errors = inventory
                                        .failures
                                        .into_iter()
                                        .map(|(mod_id, error)| {
                                            let message = format!(
                                                "Could not load models from CTMP mod `{mod_id}`"
                                            );
                                            let report = capture_gui_failure(error, &message);
                                            (mod_id, report)
                                        })
                                        .collect();
                                    (inventory.models, errors)
                                }
                                Err(error) => (
                                    Vec::new(),
                                    vec![(
                                        "ctmp".to_owned(),
                                        capture_gui_failure(
                                            error,
                                            "Could not discover CTMP model providers",
                                        ),
                                    )],
                                ),
                            };
                            eyre::Ok(parsed)
                        },
                    )
                    .await?;
                let _ = send.send(AgentChatModelLoadOutcome {
                    ollama,
                    ctmp_models: ctmp.0,
                    ctmp_errors: ctmp.1,
                });
                ctx.request_repaint();
                Ok(())
            },
        )?;
        if let Some((cancellation, _)) = self.pending_contexts.take() {
            cancellation.request_cancel("Ollama model inventory refreshed");
        }
        self.contexts = None;
        self.refresh_contexts = refresh;
        self.pending = Some((action, pending));
        self.error = None;
        Ok(())
    }

    pub fn poll(&mut self) {
        if let Some((_, pending)) = &mut self.pending_contexts {
            let contexts = match pending.try_recv() {
                Ok(Ok(contexts)) => Some(contexts),
                Ok(Err(error)) => {
                    debug!(%error, "Could not read Ollama model context metadata");
                    Some(HashMap::new())
                }
                Err(TryRecvError::Closed) => Some(HashMap::new()),
                Err(TryRecvError::Empty) => None,
            };
            if let Some(contexts) = contexts {
                self.contexts = Some(contexts);
                self.pending_contexts = None;
            }
        }
        let Some((action, pending)) = &mut self.pending else {
            return;
        };
        let outcome = match pending.try_recv() {
            Ok(outcome) => outcome,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Closed) => AgentChatModelLoadOutcome {
                ollama: AgentChatOllamaLoadStatus::Failed(capture_gui_failure(
                    eyre::eyre!("model inventory loading was interrupted"),
                    action.failure(),
                )),
                ctmp_models: Vec::new(),
                ctmp_errors: Vec::new(),
            },
        };
        let action = *action;
        self.pending = None;
        self.ctmp_errors = outcome.ctmp_errors;
        let mut combined = outcome.ctmp_models;
        match outcome.ollama {
            AgentChatOllamaLoadStatus::Loaded(mut models, running_models) => {
                models.sort_by(|left, right| left.name.cmp(&right.name));
                for model in models {
                    let loaded = running_models.context_length(&model.name);
                    combined.push(ChatModelEntry::from_ollama(model, None, loaded, None));
                }
                self.running_models = running_models;
                self.error = None;
                self.offline = false;
            }
            AgentChatOllamaLoadStatus::Offline => {
                self.offline = true;
                self.running_models = OllamaRunningModelListResponse::default();
                self.error = None;
            }
            AgentChatOllamaLoadStatus::Failed(report) => {
                self.offline &= action == AgentChatModelLoad::StartServer;
                self.error = Some((action, report));
            }
        }
        combined.sort_by(|left, right| {
            left.source
                .label()
                .cmp(right.source.label())
                .then_with(|| left.display_name.cmp(&right.display_name))
                .then_with(|| left.selector.cmp(&right.selector))
        });
        self.models = combined;
    }
}
