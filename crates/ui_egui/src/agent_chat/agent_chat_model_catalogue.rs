use crate::capture_gui_failure::capture_gui_failure;
use crate::gui_work_cache::GuiWorkCache;
use cloud_terrastodon_command::app_work::AppWorkTracker;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExecutableRequest;
use cloud_terrastodon_ollama::OllamaModelListRequest;
use cloud_terrastodon_ollama::OllamaRunningModelListRequest;
use cloud_terrastodon_ollama_types::OllamaModel;
use cloud_terrastodon_ollama_types::OllamaModelName;
use cloud_terrastodon_ollama_types::OllamaRunningModelListResponse;
use cloud_terrastodon_ollama_types::OllamaServerUrl;
use eframe::egui::Context;
use eyre::Result;
use teamy_tracing::DiagnosticReport;
use tokio::runtime::Handle;
use tokio::sync::oneshot;
use tokio::sync::oneshot::error::TryRecvError;
use tracing::debug;

type ModelInventory = (Vec<OllamaModel>, OllamaRunningModelListResponse);

/// Window-local installed models with at most one refresh in progress.
#[derive(Default)]
pub(super) struct AgentChatModelCatalogue {
    pub server: Option<OllamaServerUrl>,
    pub models: Vec<OllamaModel>,
    pub error: Option<DiagnosticReport>,
    running_models: OllamaRunningModelListResponse,
    pending: Option<oneshot::Receiver<Result<ModelInventory>>>,
    requested: bool,
}

impl AgentChatModelCatalogue {
    pub fn was_requested(&self) -> bool {
        self.requested
    }

    pub fn is_loading(&self) -> bool {
        self.pending.is_some()
    }

    pub(super) fn loaded_context_length(&self, model: &OllamaModelName) -> Option<u64> {
        self.running_models.context_length(model)
    }

    pub fn load(
        &mut self,
        executor: &CloudTerrastodonExecutor,
        cache: &GuiWorkCache,
        tracker: &AppWorkTracker,
        ctx: &Context,
        refresh: bool,
    ) -> Result<()> {
        if self.is_loading() {
            return Ok(());
        }
        self.requested = true;
        let server = OllamaServerUrl::local()?;
        self.server = Some(server.clone());
        let (send, pending) = oneshot::channel();
        let job_executor = executor.clone();
        let cache = cache.clone();
        let ctx = ctx.clone();
        tracker.spawn(
            executor.cancellation(),
            &Handle::current(),
            "Load Ollama models".to_owned(),
            async move |scope| {
                let outcome = async {
                    let executor =
                        cache.job_executor(&job_executor.with_cancellation_scope(scope))?;
                    executor
                        .join2(
                            async |child| {
                                OllamaModelListRequest {
                                    server: server.clone(),
                                }
                                .execute(&child)
                                .with_invalidation(refresh)
                                .await
                            },
                            async |child| {
                                let runners = OllamaRunningModelListRequest {
                                    server: server.clone(),
                                }
                                .execute(&child)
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
                let _ = send.send(outcome);
                ctx.request_repaint();
                Ok(())
            },
        )?;
        self.pending = Some(pending);
        self.error = None;
        Ok(())
    }

    pub fn poll(&mut self) {
        let Some(pending) = &mut self.pending else {
            return;
        };
        let outcome = match pending.try_recv() {
            Ok(outcome) => outcome,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Closed) => {
                Err(eyre::eyre!("model inventory loading was interrupted"))
            }
        };
        self.pending = None;
        match outcome {
            Ok((mut models, running_models)) => {
                models.sort_by(|left, right| left.name.cmp(&right.name));
                self.models = models;
                self.running_models = running_models;
                self.error = None;
            }
            Err(error) => {
                self.error = Some(capture_gui_failure(error, "Could not list Ollama models"))
            }
        }
    }
}
