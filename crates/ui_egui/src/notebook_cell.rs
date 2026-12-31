use crate::agent_chat::show_markdown;
use crate::authorization_session::AuthorizationSession;
use crate::capture_gui_failure::capture_gui_failure;
use crate::gui_work_cache::GuiWorkCache;
use crate::portal_page::PortalPage;
use crate::portal_tab_open::PortalTabOpen;
use crate::portal_tab_target::PortalTabTarget;
use crate::response_tooltip::ResponseTooltip;
use cloud_terrastodon_app::output::CommandError;
use cloud_terrastodon_auth_types::AzureBearerAuthenticationSelection;
use cloud_terrastodon_command::CancellationError;
use cloud_terrastodon_command::CancellationErrorExt;
use cloud_terrastodon_command::app_work::AppWorkTracker;
use cloud_terrastodon_execution::CallerPrincipal;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
#[cfg(test)]
use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_execution::ExpressionSurface;
#[cfg(test)]
use cloud_terrastodon_execution::OperationAuthorizationDecision;
use cloud_terrastodon_execution::OperationAuthorizationDecisionLog;
use cloud_terrastodon_execution::OperationAuthorizationScopeContext;
use cloud_terrastodon_shell::AgentApprovalStore;
use cloud_terrastodon_shell::AgentCommandPolicy;
use cloud_terrastodon_shell::CloudTerrastodonShellExpression;
use cloud_terrastodon_shell::CommandProfile;
use cloud_terrastodon_shell::CommandProfileId;
use cloud_terrastodon_shell::CommandProfilePolicy;
use cloud_terrastodon_shell::NotebookAgentAccess;
use cloud_terrastodon_shell::NotebookCellDisclosure;
use cloud_terrastodon_shell::NotebookCellExecutionSummary;
use cloud_terrastodon_shell::NotebookCellId;
use cloud_terrastodon_shell::NotebookCellKind;
use cloud_terrastodon_shell::NotebookCellName;
use cloud_terrastodon_shell::NotebookCellOutputShowArgs;
use cloud_terrastodon_shell::NotebookCellResult;
use cloud_terrastodon_shell::NotebookCellState;
use cloud_terrastodon_shell::NotebookId;
use cloud_terrastodon_shell::PublishedStream;
use cloud_terrastodon_shell::ShellPipelineTrace;
#[cfg(test)]
use cloud_terrastodon_shell::ShellRunAs;
use cloud_terrastodon_shell::ShellVariables;
use eframe::egui::Align;
use eframe::egui::Button;
use eframe::egui::CollapsingHeader;
use eframe::egui::Context;
use eframe::egui::Event;
use eframe::egui::Frame;
use eframe::egui::Id;
use eframe::egui::Key;
use eframe::egui::Margin;
use eframe::egui::Modifiers;
use eframe::egui::Rect;
use eframe::egui::RichText;
use eframe::egui::Sense;
use eframe::egui::Stroke;
use eframe::egui::TextEdit;
use eframe::egui::TextStyle;
use eframe::egui::Ui;
use eframe::egui::vec2;
use eyre::Result;
use eyre::bail;
use eyre::eyre;
use jiff::Timestamp;
use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;
use std::time::Instant;
use teamy_cancellation::CancellationScope;
use teamy_cancellation::CancellationToken;
use teamy_tracing::DiagnosticReport;
use teamy_tracing::capture::LogBuffer;
use tokio::runtime::Handle;
use tokio::sync::mpsc;
use tokio::sync::oneshot;
use tokio::sync::oneshot::error::TryRecvError;
use tracing::Instrument;

mod automatic_notebook_policy;
mod notebook_admission;
pub(crate) mod notebook_authorization_policy;
mod notebook_cell_action;
mod notebook_cell_approval;
mod notebook_cell_controls;
mod notebook_cell_error;
mod notebook_cell_event;
mod notebook_cell_execution;
mod notebook_cell_logs;
mod notebook_cell_output;
mod notebook_cell_permission_outcome;
mod notebook_cell_permission_stage;
mod notebook_cell_permissions;
mod notebook_cell_preflight;
mod notebook_cell_preflight_outcome;
mod notebook_cell_preview;
mod notebook_cell_run;
mod notebook_cell_trust;
pub(crate) mod notebook_input;
#[cfg(test)]
mod notebook_interaction_tests;
mod notebook_mapped_table;
mod notebook_output_action;
mod notebook_picker;
mod notebook_pipeline_trace;
mod notebook_result_tables;
mod notebook_review_outcome;
mod notebook_trace_rows;
mod rendered_cell_text;
use notebook_admission::NotebookAdmission;
use notebook_authorization_policy::ApprovalPrompt;
use notebook_authorization_policy::NotebookAuthorizationPolicy;
pub(crate) use notebook_cell_action::NotebookCellAction;
use notebook_cell_approval::NotebookCellApproval;
use notebook_cell_event::NotebookCellEvent;
use notebook_cell_execution::NotebookCellExecution;
use notebook_cell_logs::NotebookCellLogs;
pub(crate) use notebook_cell_output::NotebookCellOutput;
use notebook_cell_permissions::NotebookCellPermissions;
use notebook_cell_preflight::NotebookCellPreflight;
use notebook_cell_run::NotebookCellRun;
pub(crate) use notebook_cell_trust::NotebookCellTrust;
pub(crate) use notebook_output_action::NotebookOutputAction;
pub(crate) use rendered_cell_text::RenderedCellText;

/// One notebook cell and the run associated with its current contents.
#[derive(Default)]
pub(crate) struct NotebookCell {
    pub id: u64,
    pub cell_uuid: NotebookCellId,
    pub name: Option<NotebookCellName>,
    pub markdown: bool,
    pub editing: bool,
    pub source: String,
    pub synced_source: String,
    pub disclosure: NotebookCellDisclosure,
    pub last_execution_summary: Option<NotebookCellExecutionSummary>,
    trust: NotebookCellTrust,
    pub save_results: bool,
    pub has_saved_result: bool,
    pub save_selection: Option<(usize, bool, bool)>,
    pub automatic_save: Option<Vec<String>>,
    restored_at: Option<Timestamp>,
    auto_evaluate: bool,
    trace_enabled: bool,
    trace: Option<ShellPipelineTrace>,
    auto_run_due: Option<Instant>,
    auto_needs_review: bool,
    pub(crate) review_caller: Option<CallerPrincipal>,
    pub(crate) agent_profile_id: Option<CommandProfileId>,
    pub review: Option<Vec<String>>,
    advance_after_review: bool,
    pub(crate) pending_approval: Option<NotebookCellApproval>,
    checking: Option<NotebookCellPreflight>,
    granting: Option<std::sync::mpsc::Receiver<Result<(NotebookCellApproval, String)>>>,
    runtime_grant: Option<std::sync::mpsc::Receiver<Result<()>>>,
    runtime_approvals: Option<mpsc::UnboundedReceiver<ApprovalPrompt>>,
    runtime_approval: Option<ApprovalPrompt>,
    output: Option<NotebookCellOutput>,
    output_revision: u64,
    completed_revision: Option<u64>,
    result_expansion: Option<bool>,
    pub error: Option<DiagnosticReport>,
    error_output: Option<(DiagnosticReport, NotebookCellOutput)>,
    published_revision: Option<u64>,
    logs: Option<NotebookCellLogs>,
    pub(crate) permissions: Option<NotebookCellPermissions>,
    last_log_cursor: usize,
    last_layout: Option<(f32, bool, f32)>,
    pending: Option<NotebookCellExecution>,
    events: Option<mpsc::UnboundedReceiver<NotebookCellEvent>>,
    pause: Option<(String, oneshot::Sender<()>)>,
    pub(crate) solicitation: Option<notebook_input::NotebookInput>,
    pub(crate) picker: Option<notebook_picker::NotebookPicker>,
    live_output: Option<PublishedStream>,
    background_admitted: bool,
    detached: bool,
    published_binding: Option<String>,
    next_preview: Option<Instant>,
    preview_error: Option<String>,
}

impl NotebookCell {
    pub(crate) fn cell_caller(
        &self,
        notebook_id: &str,
        initiator: &CallerPrincipal,
    ) -> CallerPrincipal {
        CallerPrincipal::NotebookCell {
            notebook_id: notebook_id.to_owned(),
            cell_id: self.cell_uuid.to_string(),
            origin: initiator.origin(),
            chat_id: initiator.chat_id().map(str::to_owned),
        }
    }
    const AUTO_EVALUATE_DELAY: Duration = Duration::from_millis(350);

    pub fn new(id: u64, markdown: bool, source: String, trust: NotebookCellTrust) -> Self {
        Self {
            id,
            cell_uuid: NotebookCellId::new(),
            name: None,
            markdown,
            editing: true,
            synced_source: source.clone(),
            source,
            disclosure: NotebookCellDisclosure::Private,
            last_execution_summary: None,
            trust,
            auto_evaluate: true,
            ..Self::default()
        }
    }

    pub fn from_state(id: u64, state: &NotebookCellState) -> Self {
        let markdown = state.kind == NotebookCellKind::Markdown;
        Self {
            id,
            cell_uuid: state.id,
            save_results: state.save_results,
            name: state.name.clone(),
            markdown,
            editing: !markdown || state.source.trim().is_empty(),
            synced_source: state.source.clone(),
            source: state.source.clone(),
            disclosure: state.disclosure,
            last_execution_summary: state.last_execution.clone(),
            trust: NotebookCellTrust::Trusted,
            auto_evaluate: true,
            ..Self::default()
        }
    }

    pub fn restore_result(&mut self, notebook: NotebookId, variables: &ShellVariables) {
        if let Some(result) =
            variables
                .notebook_outputs
                .get(notebook, self.cell_uuid, None, Some(&self.source))
            && let NotebookCellResult::Success(value) = result.as_ref()
        {
            self.output = Some(NotebookCellOutput::preview(value.clone_receipt(), false));
            self.completed_revision = Some(self.output_revision);
            self.published_revision = Some(self.output_revision);
            self.restored_at = variables.restored.get(&self.cell_uuid).copied();
            self.auto_run_due = None;
        }
    }

    pub fn kind(&self) -> NotebookCellKind {
        if self.markdown {
            NotebookCellKind::Markdown
        } else {
            NotebookCellKind::Code
        }
    }

    pub fn needs_review(&self) -> bool {
        self.trust != NotebookCellTrust::Trusted
    }

    pub(crate) fn has_result(&self) -> bool {
        self.error.is_some()
            || self.trace.is_some()
            || self
                .output
                .as_ref()
                .is_some_and(NotebookCellOutput::is_visible)
    }

    pub(crate) fn clear_result(&mut self) {
        self.auto_needs_review = false;
        self.trace = None;
        self.output = None;
        self.restored_at = None;
        self.error = None;
        self.error_output = None;
        self.last_layout = None;
    }

    // Auto-evaluation and failures during preparation have no persisted run
    // event. Publish them through the same session as manually completed runs.
    pub(crate) fn sync_result(&mut self, notebook: NotebookId, variables: &ShellVariables) {
        let results = &variables.notebook_outputs;
        if let Some(error) = &self.error {
            if self
                .error_output
                .as_ref()
                .is_none_or(|(previous, _)| !Arc::ptr_eq(&previous.report, &error.report))
            {
                let failure = CommandError::capture(&error.report, error.to_string());
                let styled = error.styled().to_string();
                results.record(
                    notebook,
                    self.cell_uuid,
                    None,
                    &self.source,
                    NotebookCellResult::Failure {
                        styled_report: (failure.report != styled).then_some(styled),
                        error: failure.clone(),
                        provenance: NotebookCellResult::failure_provenance(
                            &self.source,
                            &error.report,
                            variables,
                        ),
                    },
                );
                self.error_output = Some((
                    error.clone(),
                    NotebookCellOutput::preview(failure.into_output(), false),
                ));
                self.published_revision = Some(self.output_revision);
                self.last_layout = None;
            }
        } else {
            self.error_output = None;
            if let Some(output) = &self.output
                && self.completed_revision == Some(self.output_revision)
            {
                if self.published_revision != Some(self.output_revision) {
                    results.record(
                        notebook,
                        self.cell_uuid,
                        None,
                        &self.source,
                        NotebookCellResult::Success(output.value.clone_receipt()),
                    );
                    self.published_revision = Some(self.output_revision);
                }
            } else if self.published_revision.take().is_some() {
                results.clear_cell(notebook, self.cell_uuid);
            }
        }
    }

    pub(crate) fn set_result_expanded(&mut self, expanded: bool) {
        if self.has_result() {
            self.result_expansion = Some(expanded);
            self.last_layout = None;
        }
    }

    pub(crate) fn culled_height(
        &self,
        available_width: f32,
        demo_mode: bool,
        has_focus: bool,
    ) -> Option<f32> {
        if has_focus
            || self.pending.is_some()
            || self.auto_run_due.is_some()
            || self.review.is_some()
            || self.pending_approval.is_some()
            || self.checking.is_some()
            || self.granting.is_some()
            || self.picker.is_some()
            || self.solicitation.is_some()
            || self.result_expansion.is_some()
        {
            return None;
        }
        let (width, cached_demo, height) = self.last_layout?;
        ((width - available_width).abs() <= 1.0 && cached_demo == demo_mode).then_some(height)
    }

    pub(crate) fn trust(&mut self) {
        self.trust = NotebookCellTrust::Trusted;
        self.review_caller = None;
        self.review = None;
        self.advance_after_review = false;
        self.last_layout = None;
    }

    pub fn poll_run(
        &mut self,
        variables: &mut ShellVariables,
    ) -> Option<NotebookCellExecutionSummary> {
        // Observe completion first so a stream admitted immediately before the task
        // returns always reaches the workspace before the final result is processed.
        let job = self.pending.as_mut()?;
        let actor = job.origin;
        let was_automatic = job.automatic;
        let was_cancelled = job.cancellation.is_cancelled();
        let cancel_reason = job.cancellation.cancellation_reason();
        let completion = job.completion.try_recv();
        let mut result = match self.poll_events(variables) {
            Ok(()) => match completion {
                Ok(result) => result,
                Err(TryRecvError::Empty) => return None,
                Err(TryRecvError::Closed) => {
                    if was_cancelled {
                        Err(CancellationError::new(
                            cancel_reason.unwrap_or_else(|| "Cell cancelled".to_owned()),
                        )
                        .into())
                    } else {
                        Err(eyre!("Cell task stopped before returning a result"))
                    }
                }
            },
            Err(error) => {
                self.cancel_execution("could not publish notebook stream");
                Err(error)
            }
        };
        let published = self.published_binding.take();
        let result_items = self
            .live_output
            .as_ref()
            .is_some_and(cloud_terrastodon_shell::stream_is_result);
        // Some failures arrive between frames, before a preview was rendered.
        // Keep the last accepted rows inspectable beside the terminal error.
        if result.is_err()
            && let Some(handle) = &self.live_output
            && let Ok(snapshot) = handle.snapshot()
        {
            let mut preview = NotebookCellOutput::preview(snapshot, result_items);
            preview.attach_stream(handle);
            self.output = Some(preview);
            self.preview_error = None;
        } else if let Ok(run) = &mut result
            && let Some(handle) = &self.live_output
        {
            run.output.attach_stream(handle);
        }
        self.clear_runtime();
        self.last_layout = None;
        match result {
            Ok(mut run) => {
                run.output.result_items = result_items;
                let mut assigned_variables = Vec::with_capacity(run.assignments.len());
                for name in run.removals {
                    assigned_variables.push(name.clone());
                    variables.remove(&name);
                }
                if let Some(name) = &published {
                    assigned_variables.push(name.clone());
                }
                for (name, value) in run.assignments {
                    if published.as_ref() == Some(&name) {
                        // An old producer finishing must never overwrite a newer binding.
                        continue;
                    }
                    assigned_variables.push(name.clone());
                    if let Err(error) = variables.set(&name, value) {
                        self.error = Some(capture_gui_failure(
                            error,
                            "Could not assign shell variable",
                        ));
                        return None;
                    }
                }
                let output_shape = run
                    .output
                    .value
                    .peek_facet()
                    .map(|peek| peek.shape().to_string());
                let row_count = run
                    .output
                    .value
                    .peek_facet()
                    .and_then(|peek| peek.into_list_like().ok())
                    .map(|list| list.len());
                let preview = run
                    .output
                    .value
                    .peek_facet()
                    .filter(|_| !run.output.value.provenance().has_hidden_content())
                    .and_then(|peek| peek.as_str())
                    .map(NotebookCellExecutionSummary::bounded_preview);
                for name in &assigned_variables {
                    if variables.get(name).is_some() {
                        variables.writers.insert(name.clone(), self.cell_uuid);
                    }
                }
                self.restored_at = None;
                self.output = Some(run.output);
                self.completed_revision = Some(self.output_revision);
                if was_automatic {
                    self.automatic_save = Some(assigned_variables);
                    return None;
                }
                let (_, referenced_variables) =
                    NotebookCellState::extract_variable_dependencies(self.kind(), &run.command);
                let summary = NotebookCellExecutionSummary {
                    executed_at: Timestamp::now(),
                    actor,
                    command: run.command,
                    succeeded: true,
                    output_shape,
                    row_count,
                    preview,
                    error_summary: None,
                    assigned_variables,
                    referenced_variables,
                };
                self.last_execution_summary = Some(summary.clone());
                Some(summary)
            }
            Err(error)
                if was_automatic
                    && error
                        .downcast_ref::<cloud_terrastodon_execution::InvocationDenied>()
                        .is_some_and(|denial| denial.is_approval_required()) =>
            {
                self.auto_needs_review = true;
                self.last_layout = None;
                None
            }
            Err(error) => {
                let is_cancellation = error.is_cancellation();
                self.error = Some(capture_gui_failure(error, "Shell cell failed"));
                if was_automatic {
                    self.automatic_save = Some(Vec::new());
                    return None;
                }
                let (assigned_variables, referenced_variables) =
                    NotebookCellState::extract_variable_dependencies(self.kind(), &self.source);
                let summary = NotebookCellExecutionSummary {
                    executed_at: Timestamp::now(),
                    actor,
                    command: self.source.clone(),
                    succeeded: false,
                    output_shape: None,
                    row_count: None,
                    preview: None,
                    // Full diagnostics can contain local paths and private arguments.
                    error_summary: Some(
                        if is_cancellation {
                            "Cell execution cancelled"
                        } else {
                            "Cell execution failed"
                        }
                        .into(),
                    ),
                    assigned_variables,
                    referenced_variables,
                };
                self.last_execution_summary = Some(summary.clone());
                Some(summary)
            }
        }
    }

    fn poll_events(&mut self, variables: &mut ShellVariables) -> Result<()> {
        while let Some(event) = self.events.as_mut().and_then(|rx| rx.try_recv().ok()) {
            match event {
                NotebookCellEvent::Trace(trace) => {
                    if self.trace_enabled {
                        self.trace = Some(trace);
                        self.last_layout = None;
                    }
                }
                NotebookCellEvent::Solicit(input) => {
                    self.solicitation = Some(input);
                    self.last_layout = None;
                }
                NotebookCellEvent::Pick(picker) => {
                    self.picker = Some(*picker);
                    self.last_layout = None;
                }
                NotebookCellEvent::PermissionsPreflight(permissions) => {
                    self.permissions = Some(permissions);
                    self.last_layout = None;
                }
                NotebookCellEvent::Permission(stage) => {
                    self.permissions
                        .get_or_insert_default()
                        .record_runtime(stage);
                    self.last_layout = None;
                }
                NotebookCellEvent::Pause { label, resume } => {
                    if !resume.is_closed() {
                        self.pause = Some((label, resume));
                        self.last_layout = None;
                    }
                }
                NotebookCellEvent::Stream {
                    background,
                    binding,
                    value,
                } => {
                    if background && !self.background_admitted {
                        if let Some(name) = binding {
                            variables.set(&name, value.handle())?;
                            self.published_binding = Some(name);
                        }
                        self.background_admitted = true;
                    }
                    self.live_output = Some(value);
                    self.next_preview = None;
                    self.preview_error = None;
                }
            }
        }
        Ok(())
    }

    // Keep polling events, approvals and completion while the session owns the job.
    fn detach(&mut self) {
        self.detached = true;
    }
    fn clear_runtime(&mut self) {
        self.pending = None;
        self.events = None;
        self.solicitation = None;
        self.picker = None;
        self.pause = None;
        self.live_output = None;
        self.next_preview = None;
        self.preview_error = None;
        self.background_admitted = false;
        self.detached = false;
        self.published_binding = None;
        self.cancel_runtime_approvals();
    }

    pub(crate) fn cancel_execution(&mut self, reason: &'static str) {
        self.solicitation = None;
        self.picker = None;
        if let Some(check) = self.checking.take() {
            check.cancellation.request_cancel(reason);
        }
        self.granting = None;
        if let Some(job) = &self.pending {
            job.cancellation.request_cancel(reason);
        }
        self.pause = None;
        self.cancel_runtime_approvals();
    }

    fn cancel_runtime_approvals(&mut self) {
        self.runtime_approvals = None;
        self.runtime_approval = None;
    }

    fn show_runtime_approval(
        &mut self,
        ui: &mut Ui,
        log: &OperationAuthorizationDecisionLog,
        executor: &CloudTerrastodonExecutor,
        profile: &CommandProfileId,
        demo_mode: bool,
        navigation: &mut Option<PortalTabOpen>,
    ) {
        if let Some(Err(error)) = crate::background_load::receive(&mut self.runtime_grant) {
            self.error = Some(capture_gui_failure(
                error,
                "Could not apply Notebook permission",
            ));
        }
        if self
            .runtime_approval
            .as_ref()
            .is_some_and(|(_, sender)| sender.is_closed())
        {
            self.runtime_approval = None;
        }
        if self.runtime_approval.is_none() {
            self.runtime_approval = self
                .runtime_approvals
                .as_mut()
                .and_then(|rx| rx.try_recv().ok());
        }
        let Some((approval, _)) = &mut self.runtime_approval else {
            return;
        };
        self.last_layout = None;
        ui.separator();
        let (submitted, cancelled) = ui
            .indent(("cell-runtime-approval", self.output_revision), |ui| {
                let heading = if approval.stages.len() == 1 {
                    "Waiting for permission".to_owned()
                } else {
                    format!("Waiting for {} permissions", approval.stages.len())
                };
                ui.strong(heading);
                let submitted = approval.show_review(ui, executor, profile, demo_mode, navigation);
                let cancelled = ui.button("Cancel").clicked();
                (submitted, cancelled)
            })
            .inner;
        if submitted && let Some((approval, sender)) = self.runtime_approval.take() {
            let log = log.clone();
            self.runtime_grant = Some(crate::background_load::launch(ui, move || {
                if !sender.is_closed() {
                    let _ = sender.send(approval.submit(&log)?);
                }
                Ok(())
            }));
        } else if cancelled {
            // Dropping the reply cancels this wait without recording a decision.
            self.runtime_approval = None;
        }
    }

    fn show_pause(&mut self, ui: &mut Ui) {
        if let Some((label, response)) = self.pause.as_ref() {
            if response.is_closed() {
                self.pause = None;
                return;
            }
            ui.separator();
            let (resume, cancel) = ui
                .push_id(("pause", self.output_revision), |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.strong("Waiting for input");
                        (
                            ui.button(if label.trim().is_empty() {
                                "Continue"
                            } else {
                                label.as_str()
                            })
                            .clicked(),
                            ui.button("Cancel").clicked(),
                        )
                    })
                    .inner
                })
                .inner;
            if cancel {
                self.cancel_execution("pause cancelled");
            } else if resume {
                self.resume_pause();
            }
        }
    }

    pub(crate) fn at_pause(&self) -> bool {
        self.pause.is_some()
    }

    pub(crate) fn resume_pause(&mut self) -> bool {
        self.pause
            .take()
            .is_some_and(|(_, response)| response.send(()).is_ok())
    }

    pub(crate) fn has_task(&self) -> bool {
        self.pending.is_some()
    }

    pub(crate) fn is_running(&self) -> bool {
        self.pending.is_some() || self.checking.is_some() || self.granting.is_some()
    }

    pub(crate) fn has_pending_logs(&self) -> bool {
        self.logs.as_ref().is_some_and(|logs| !logs.is_complete())
    }

    pub(crate) fn active_started_at(&self) -> Option<Instant> {
        self.pending
            .as_ref()
            .map(|job| job.started_at)
            .or_else(|| self.checking.as_ref().map(|check| check.started_at))
    }

    pub(crate) fn is_cancelling(&self) -> bool {
        self.pending
            .as_ref()
            .is_some_and(|job| job.cancellation.is_cancelled())
            || self
                .checking
                .as_ref()
                .is_some_and(|check| check.cancellation.is_cancelled())
    }

    pub(crate) fn is_automatic(&self) -> bool {
        self.pending.as_ref().is_some_and(|job| job.automatic)
    }

    #[cfg(test)]
    pub(crate) fn begin_test_run(&mut self) -> CancellationToken {
        let cancellation = CancellationToken::new();
        self.pending = Some(NotebookCellExecution::new(
            ExecutionOrigin::User,
            oneshot::channel().1,
            cancellation.clone(),
            false,
        ));
        cancellation
    }

    #[cfg(test)]
    pub(crate) fn begin_test_run_at(&mut self, revision: u64) -> CancellationToken {
        self.output_revision = revision;
        self.begin_test_run()
    }

    #[cfg(test)]
    pub(crate) fn clear_runtime_for_test(&mut self, completed_revision: u64) {
        self.clear_runtime();
        self.output_revision = completed_revision;
        self.completed_revision = Some(completed_revision);
    }

    pub(crate) fn can_retry_approval(&self) -> bool {
        !self.has_task()
            && self.checking.is_none()
            && self.granting.is_none()
            && (self.pending_approval.is_some() || self.review.is_some())
            && !self.source.trim().is_empty()
    }

    pub(crate) fn needs_response(&self) -> bool {
        self.solicitation.is_some()
            || self.picker.is_some()
            || self.pause.is_some()
            || self.pending_approval.is_some()
            || self.review.is_some()
            || self.runtime_approval.is_some()
            || self
                .runtime_approvals
                .as_ref()
                .is_some_and(|rx| !rx.is_empty())
    }

    pub(crate) fn stop_scheduled(&mut self, revision: u64, cancel_task: bool) {
        if self.output_revision == revision && self.background_admitted {
            return;
        }
        if self.output_revision == revision && (cancel_task || self.needs_response()) {
            self.cancel_execution("Run all stopped");
        } else if self.output_revision + 1 == revision {
            self.pending_approval = None;
            self.granting = None;
            if let Some(check) = self.checking.take() {
                check.cancellation.request_cancel("Run all stopped");
            }
            self.review_caller = None;
            self.review = None;
            self.advance_after_review = false;
        }
    }

    pub(crate) fn scheduled_status(
        &self,
        revision: u64,
    ) -> crate::notebook_run_progress::NotebookRunProgress {
        use crate::notebook_run_progress::NotebookRunProgress;
        if self.output_revision + 1 == revision
            && (self.checking.is_some() || self.granting.is_some() || self.needs_response())
        {
            return NotebookRunProgress::Waiting;
        }
        if revision != self.output_revision {
            return NotebookRunProgress::Stopped;
        }
        if self.pending.is_some() {
            if self.background_admitted {
                NotebookRunProgress::Background
            } else {
                NotebookRunProgress::Waiting
            }
        } else if self.completed_revision == Some(revision) {
            NotebookRunProgress::Complete
        } else {
            NotebookRunProgress::Stopped
        }
    }

    pub(crate) fn prepare_scheduled_run(
        &mut self,
        variables: &ShellVariables,
    ) -> Result<(u64, bool)> {
        self.auto_run_due = None;
        self.stop_automatic_run("Run all started");
        if self.is_running() || self.needs_response() {
            bail!("Cell is already running or awaiting review");
        }
        self.clear_result();
        self.advance_after_review = false;
        Ok((
            self.output_revision + 1,
            self.needs_review() && self.review(variables)?,
        ))
    }

    pub fn poll_logs(&mut self, capture: &LogBuffer, tail_cursor: usize) {
        self.last_log_cursor = tail_cursor;
        let complete = !self.is_running();
        if let Some(logs) = &mut self.logs {
            logs.poll(capture, complete);
        }
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "Cell controls use the notebook state, execution handles, and account renderer directly"
    )]
    pub fn show(
        &mut self,
        ui: &mut Ui,
        variables: &mut ShellVariables,
        executor: &CloudTerrastodonExecutor,
        cache: &GuiWorkCache,
        tracker: &AppWorkTracker,
        notebook_id: &str,
        human_profile: &CommandProfile,
        decision_log: &OperationAuthorizationDecisionLog,
        focus: bool,
        selected: bool,
        index: usize,
        batch_running: bool,
        cell_active_in_run: bool,
        demo_mode: bool,
        show_account: impl FnMut(&mut Ui, AzureBearerAuthenticationSelection),
    ) -> Option<NotebookCellAction> {
        let available_width = ui.available_width();
        let editor_id = ui.make_persistent_id("shell-cell-editor");
        if focus {
            ui.memory_mut(|memory| memory.request_focus(editor_id));
        }
        let (mut run, advance) = Self::take_shortcuts(ui, editor_id);
        let area = Rect::from_min_size(
            ui.next_widget_position(),
            vec2(
                available_width,
                self.last_layout.map_or(52.0, |(_, _, h)| h),
            ),
        );
        let frame = Frame::NONE
            .fill(if selected {
                ui.visuals().selection.bg_fill.gamma_multiply(0.21)
            } else {
                eframe::egui::Color32::TRANSPARENT
            })
            .corner_radius(4)
            .inner_margin(Margin {
                left: Self::GUTTER,
                right: 3,
                top: 3,
                bottom: 3,
            });
        let toolbar = self.show_toolbar(
            ui,
            area,
            variables,
            index,
            batch_running,
            cell_active_in_run,
            &mut run,
        );
        let remove = matches!(toolbar, Some(NotebookCellAction::Remove));
        self.show_play(ui, area, editor_id, &mut run);
        let cell = frame.show(ui, |ui| {
            let body_width = ui.available_width();
            ui.set_min_width(body_width);
            ui.set_min_height(44.0);
            ui.spacing_mut().item_spacing.y = 5.0;
            let source_committed = self.show_source(ui, editor_id);
            self.show_status(ui);
            if run {
                self.auto_run_due = None;
                self.stop_automatic_run("shell cell started manually");
            } else if !remove {
                self.run_automatic_if_due(
                    Instant::now(), ui.ctx(), variables, executor, cache, tracker, notebook_id, human_profile, decision_log,
                );
            }
            let mut advance_cell = false;
            if run && self.can_retry_approval() && !remove {
                self.pending_approval = None;
                self.review = None;
                self.review_caller = None;
                self.advance_after_review = false;
                self.last_layout = None;
            }
            if run && !self.is_running() && !self.needs_response() && !remove {
                if self.markdown {
                    self.editing = false;
                    ui.memory_mut(|memory| memory.request_focus(editor_id));
                    advance_cell = advance;
                    ui.ctx().request_repaint();
                } else if self.source.trim().is_empty() {
                    advance_cell = advance;
                } else {
                    self.clear_result();
                    let result: Result<bool> = (|| {
                        if self.needs_review() && self.review(variables)? {
                            self.advance_after_review = advance;
                            return Ok(false);
                        }
                        self.authorize_and_start(
                            ui.ctx(),
                            variables,
                            executor,
                            cache,
                            tracker,
                            notebook_id,
                            human_profile,
                            decision_log,
                            advance,
                        )
                    })();
                    match result {
                        Ok(advance) => advance_cell = advance,
                        Err(error) => {
                            self.error =
                                Some(capture_gui_failure(error, "Shell cell could not start"))
                        }
                    }
                    if !advance_cell {
                        ui.memory_mut(|memory| memory.request_focus(editor_id));
                    }
                }
            }
            if let Some(stages) = &self.review {
                ui.separator();
                ui.label("Review the commands for this run");
                for stage in stages {
                    ui.monospace(stage);
                }
                ui.horizontal_wrapped(|ui| {
                    let run_once = ui.button("Run once").clicked();
                    let trust = ui.button("Trust this cell and run")
                        .tooltip_above("Keep this cell trusted while editing it in this window. A new paste requires review again.")
                        .clicked();
                    if run_once || trust {
                        let advance = self.advance_after_review;
                        let executor=&executor.clone().with_caller(self.review_caller.clone().unwrap_or_else(||executor.caller().clone()));match self.start_reviewed_authorized(
                            ui.ctx(),
                            variables,
                            executor,
                            cache,
                            tracker,
                            notebook_id,
                            human_profile,
                            decision_log,
                            trust,
                            advance,
                        ) {
                            Ok(should_advance) => {
                                advance_cell = should_advance;
                                if !should_advance {
                                    ui.memory_mut(|memory| memory.request_focus(editor_id));
                                }
                            }
                            Err(error) => {
                                self.error =
                                    Some(capture_gui_failure(error, "Shell cell could not start"))
                            }
                        }
                    }
                    if ui.button("Cancel review").clicked() {
                        self.review_caller=None;self.review = None;
                        self.advance_after_review = false;
                        ui.memory_mut(|memory| memory.request_focus(editor_id));
                    }
                });
            }
            let mut review_navigation = None;
            self.show_pause(ui);
            if let Some(input) = &mut self.solicitation {
                let (open, cancel) = input.show(ui, variables, notebook_id.parse().ok());
                if let Some(open) = open {
                    review_navigation = Some(open);
                }
                if cancel {
                    self.cancel_execution("Input cancelled");
                }
            }
            if let Some(picker) = &mut self.picker {
                ui.separator();
                let cancel = ui
                    .push_id(("pick", self.output_revision), |ui| picker.show(ui))
                    .inner;
                if cancel {
                    self.cancel_execution("Selection cancelled");
                }
            }
            let checked = self.checking.as_mut().and_then(|preflight| {
                let result = crate::background_load::receive(&mut preflight.receiver)?;
                Some((result, preflight.started_at))
            });
            if let Some((result, started_at)) = checked {
                self.checking = None;
                let started = result.and_then(|(mut approval, source, caller, ready_expression)| {
                    eyre::ensure!(source == self.source, "Cell changed during authorization");
                    self.permissions = Some(std::mem::take(&mut approval.permissions));
                    self.last_layout = None;
                    if let Some(denial) = approval.denied.take() {
                        bail!("{denial}");
                    }
                    if !approval.stages.is_empty() {
                        self.pending_approval = Some(approval);
                        self.last_layout = None;
                        return Ok(false);
                    }
                    let authorized = executor.with_scope_context(approval.scope_context).with_caller(caller);
                    let expression = match ready_expression {
                        Some(expression) => expression,
                        None => source.parse()?,
                    };
                    let logs = self.logs.take();
                    self.start_expression_with(
                        expression, ui.ctx(), variables, &authorized, cache, tracker,
                        NotebookAdmission::Manual(human_profile.clone(), decision_log.clone()),
                        started_at,
                        logs,
                    )?;
                    Ok(approval.advance_after_approval)
                });
                match started {
                    Ok(advance) => advance_cell = advance,
                    Err(error) => self.error = Some(capture_gui_failure(error, "Notebook authorization failed")),
                }
            }
            self.show_runtime_approval(ui, decision_log, executor, &human_profile.id, demo_mode, &mut review_navigation);
            if let Some(approval) = &mut self.pending_approval {
                ui.separator();
                let (submission, cancel) = ui
                    .indent(("cell-approval", self.output_revision), |ui| {
                        let heading = if approval.stages.len() == 1 {
                            "Review operation".to_owned()
                        } else {
                            format!("Review {} operations", approval.stages.len())
                        };
                        ui.strong(heading);
                        let submission = approval.show_review(
                            ui,
                            executor,
                            &human_profile.id,
                            demo_mode,
                            &mut review_navigation,
                        );
                        let cancel = ui.button("Cancel").clicked();
                        (submission, cancel)
                    })
                    .inner;
                if submission && let Some(approval) = self.pending_approval.take() {
                    self.last_layout = None;
                    let log = decision_log.clone();
                    if !approval.denies() {
                        let source = self.source.clone();
                        self.granting = Some(crate::background_load::launch(ui, move || {
                            approval.submit(&log)?;
                            Ok((approval, source))
                        }));
                    } else {
                        self.runtime_grant = Some(crate::background_load::launch(ui, move || {
                            approval.submit(&log).map(|_| ())
                        }));
                    }
                } else if cancel {
                    self.pending_approval = None;
                    self.last_layout = None;
                    ui.memory_mut(|memory| memory.request_focus(editor_id));
                }
            }
            if let Some(result) = crate::background_load::receive(&mut self.granting) {
                let result = result.and_then(|(approved, source)| {
                    eyre::ensure!(source == self.source, "Cell changed during approval");
                    let caller = approved.stages.first()
                        .ok_or_else(|| eyre::eyre!("Missing approval caller"))?.0.effective_caller();
                    self.authorize_in_run(
                        ui.ctx(), variables, &executor.clone().with_caller(caller),
                        approved.scope_context, human_profile, decision_log, approved.advance_after_approval,
                    )
                });
                match result {
                    Ok(advance) => advance_cell = advance,
                    Err(error) => self.error = Some(capture_gui_failure(error, "Could not apply Notebook permission")),
                }
            }
            let resize_id = ui.make_persistent_id("result-height");
            if !self.detached && let Some(value) = &self.live_output {
                ui.monospace(cloud_terrastodon_shell::stream_progress(value));
                let now = Instant::now();
                if self.next_preview.is_none_or(|next| next <= now)
                    && self.output.as_ref().is_none_or(|output| {
                        value.item_count() != output.arrivals.len()
                    })
                {
                    self.next_preview = Some(now + Duration::from_millis(200));
                    match value.snapshot() {
                        Ok(snapshot) => {
                            let mut preview = NotebookCellOutput::preview(
                                snapshot,
                                cloud_terrastodon_shell::stream_is_result(value),
                            );
                            preview.attach_stream(value);
                            self.output = Some(preview);
                            self.preview_error = None;
                        }
                        Err(error) => self.preview_error = Some(format!("Preview unavailable · {error}")),
                    }
                }
                if let Some(error) = &self.preview_error {
                    ui.weak(error);
                }
            }
            let notebook = notebook_id.parse::<NotebookId>().ok();
            if let Some(id) = notebook {
                self.sync_result(id, variables);
            }
            let output_action =
                self.show_result(ui, resize_id, demo_mode, executor.cancellation(), show_account);

            if !demo_mode {
                if !self.markdown && self.permissions.as_ref().is_some_and(|p| !p.is_empty()) {
                    ui.scope(|ui| {
                        ui.set_max_width(body_width);
                        ui.separator();
                        NotebookCellPermissions::show(self.permissions.as_ref(), ui);
                    });
                }
                if !self.markdown && let Some(notebook) = notebook {
                    // Output renderers can expand the parent Ui. Align the cell
                    // address to the original editor width even for wide output.
                    ui.scope(|ui| {
                        ui.set_max_width(body_width);
                        NotebookCellLogs::show(self.logs.as_mut(), ui, NotebookCellOutputShowArgs {
                            pid: None,
                            notebook: Some(notebook),
                            cell: self.cell_uuid,
                        });
                    });
                }
                if self.is_running() {
                    ui.ctx().request_repaint_after(Duration::from_millis(100));
                }
            }
            if toolbar.is_some() {
                toolbar
            } else if advance_cell {
                Some(NotebookCellAction::Advance)
            } else if let Some(open) = review_navigation {
                Some(NotebookCellAction::Output(NotebookOutputAction::Open(open)))
            } else if let Some(output_action) = output_action {
                Some(NotebookCellAction::Output(output_action))
            } else if (source_committed || run) && self.source != self.synced_source {
                Some(NotebookCellAction::SourceCommitted)
            } else {
                None
            }
        });
        let gutter_action =
            self.show_gutter(ui, cell.response.rect, index, selected, batch_running);
        if selected || ui.memory(|memory| memory.has_focus(editor_id)) {
            let rail = cell.response.rect.shrink2(vec2(2.0, 3.0));
            ui.painter().vline(
                rail.left(),
                rail.y_range(),
                Stroke::new(2.5, ui.visuals().selection.bg_fill),
            );
        }
        if focus {
            cell.response.scroll_to_me(Some(Align::Center));
        }
        self.last_layout = Some((available_width, demo_mode, cell.response.rect.height()));
        gutter_action.or(cell.inner)
    }

    fn show_result(
        &mut self,
        ui: &mut Ui,
        resize_id: Id,
        demo_mode: bool,
        scope: &CancellationScope,
        mut show_account: impl FnMut(&mut Ui, AzureBearerAuthenticationSelection),
    ) -> Option<NotebookOutputAction> {
        let expanded = self.result_expansion.take();
        if !self.has_result() {
            return None;
        }
        if let Some(at) = self.restored_at {
            ui.weak(format!("Saved snapshot · {}", crate::format_timestamp(at)));
        }
        let action = CollapsingHeader::new("Result")
            .default_open(true)
            .open(expanded)
            .show(ui, |ui| {
                if let Some(trace) = &self.trace {
                    let has_final = self.error_output.is_some()
                        || self
                            .output
                            .as_ref()
                            .is_some_and(NotebookCellOutput::is_visible);
                    let view_id =
                        ui.make_persistent_id(("trace-view", self.error_output.is_some()));
                    let mut tracing = ui
                        .data(|data| data.get_temp::<bool>(view_id))
                        .unwrap_or(self.error_output.is_none());
                    if has_final {
                        ui.horizontal_wrapped(|ui| {
                            ui.selectable_value(&mut tracing, false, "Final result");
                            ui.selectable_value(&mut tracing, true, "Pipeline trace");
                        });
                        ui.data_mut(|data| data.insert_temp(view_id, tracing));
                    }
                    if tracing || !has_final {
                        return ui
                            .push_id(("trace", self.output_revision), |ui| {
                                notebook_pipeline_trace::show(
                                    ui,
                                    trace,
                                    demo_mode,
                                    scope,
                                    &mut show_account,
                                )
                            })
                            .inner;
                    }
                }
                if let Some((error, output)) = &self.error_output {
                    if let Some(owner) =
                        crate::mod_manager::ModManager::disabled_owner(&error.to_string())
                        && let Some(open) = PortalTabOpen::from_navigation_item(
                            &ui.button(format!("Open Mods · {owner}")),
                            || PortalTabTarget::Page(PortalPage::Mods),
                            |drag| {
                                let owner = owner.to_owned();
                                drag.after_open(move |app, _| app.mods.focus(owner.clone()));
                            },
                        )
                    {
                        return Some(NotebookOutputAction::OpenMods(open, owner.to_owned()));
                    }
                    ui.push_id(("failure", Arc::as_ptr(&error.report)), |ui| {
                        output.show_with_diagnostic(
                            ui,
                            resize_id.with("failure"),
                            demo_mode,
                            scope,
                            Some((&self.source, error)),
                            |_, _| {},
                        )
                    });
                    // A stream may have yielded rows before failing.
                    if self.output.is_some() {
                        ui.weak("Partial output");
                    }
                }
                let output = self.output.as_ref().filter(|output| output.is_visible())?;
                ui.push_id(self.output_revision, |ui| {
                    output.show(ui, resize_id, demo_mode, scope, show_account)
                })
                .inner
            })
            .body_returned
            .flatten();
        if let Some(output) = self.output.as_ref().filter(|output| output.is_visible()) {
            CollapsingHeader::new("Result shape").show(ui, |ui| {
                ui.push_id(self.output_revision, |ui| {
                    output.show_shape(ui, resize_id.with("shape"), demo_mode, scope);
                });
            });
        }
        action
    }

    fn show_disclosure(&mut self, ui: &mut Ui) -> Option<NotebookCellDisclosure> {
        let shared = self.disclosure.allows_agent_read();
        let label = if shared {
            RichText::new(self.disclosure.label()).small()
        } else {
            RichText::new(self.disclosure.label()).small().weak()
        };
        let tooltip = if shared {
            "This cell's output can be read by the paired Agent. Click to make it Private (human-only)."
        } else {
            "Private by default: the paired Agent cannot read this cell's output without explicit disclosure. Click to share with the Agent."
        };
        if ui
            .add(
                Button::new(label)
                    .selected(shared)
                    .frame_when_inactive(shared),
            )
            .tooltip_above(tooltip)
            .clicked()
        {
            let next = self.disclosure.toggled();
            self.disclosure = next;
            self.last_layout = None;
            return Some(next);
        }
        None
    }

    fn show_trust(&mut self, ui: &mut Ui) {
        let trust = self.trust;
        if self.needs_review() {
            ui.menu_button(trust.label(), |ui| {
                if ui.button("Trust this cell").clicked() {
                    self.trust();
                    ui.close();
                }
            })
            .response
            .tooltip_above(trust.tooltip());
        } else {
            ui.weak(trust.label()).tooltip_above(trust.tooltip());
        }
    }

    fn show_source(&mut self, ui: &mut Ui, editor_id: Id) -> bool {
        if self.markdown && !self.editing {
            let preview = ui.scope(|ui| {
                ui.set_min_size(vec2(ui.available_width(), 18.0));
                show_markdown(ui, &self.source);
            });
            let response = ui.interact(
                preview.response.rect,
                editor_id,
                Sense::focusable_noninteractive(),
            );
            if ui.rect_contains_pointer(response.rect)
                && ui.input(|input| input.pointer.primary_clicked())
            {
                response.request_focus();
            }
            return false;
        }
        let clipboard_edit = !self.markdown
            && ui.memory(|memory| memory.has_focus(editor_id))
            && ui.input(|input| {
                input
                    .events
                    .iter()
                    .any(|event| matches!(event, Event::Paste(text) if !text.is_empty()))
            });
        // An inactive TextEdit surrenders keyboard focus. A borrowed str keeps
        // selection and Ctrl+Enter active without allowing changes during a run.
        let mut locked;
        let read_only = self.pending.as_ref().is_some_and(|job| !job.automatic)
            || self.checking.is_some()
            || self.granting.is_some();
        let source: &mut dyn eframe::egui::TextBuffer = if read_only {
            locked = self.source.as_str();
            &mut locked
        } else {
            &mut self.source
        };
        let mut layouter =
            |ui: &eframe::egui::Ui, text: &dyn eframe::egui::TextBuffer, wrap_width: f32| {
                let mut job = crate::agent_chat::rule_highlight(ui, text.as_str());
                job.wrap.max_width = wrap_width;
                ui.painter().layout_job(job)
            };
        let mut editor = TextEdit::multiline(source)
            .id(editor_id)
            .font(if self.markdown {
                TextStyle::Body
            } else {
                TextStyle::Monospace
            })
            .hint_text(if self.markdown {
                "Write Markdown"
            } else {
                "Enter a shell expression"
            })
            .desired_width(f32::INFINITY)
            .margin(Margin::symmetric(10, 9))
            .desired_rows(1);
        if !self.markdown {
            editor = editor.layouter(&mut layouter);
        }
        let response = ui.add(editor);
        if !read_only && response.changed() {
            self.stop_automatic_run("shell cell source changed");
            self.review_caller = None;
            self.review = None;
            self.advance_after_review = false;
            self.pending_approval = None;
            self.checking = None;
            self.clear_result();
            self.logs = None;
            self.permissions = None;
            if self.source.trim().is_empty() {
                self.trust = NotebookCellTrust::Trusted;
            } else if clipboard_edit {
                self.trust = NotebookCellTrust::UntrustedClipboard;
            }
            self.schedule_automatic_run(ui.ctx(), Instant::now());
        }
        response.lost_focus()
    }

    fn schedule_automatic_run(&mut self, ctx: &Context, now: Instant) {
        self.auto_run_due = None;
        if self.auto_evaluate
            && !self.markdown
            && !self.needs_review()
            && !self.source.trim().is_empty()
        {
            self.auto_run_due = Some(now + Self::AUTO_EVALUATE_DELAY);
            ctx.request_repaint_after(Self::AUTO_EVALUATE_DELAY);
        }
    }

    fn stop_automatic_run(&mut self, reason: &'static str) {
        if self.is_automatic() {
            self.cancel_execution(reason);
            self.clear_runtime();
        }
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "Automatic preview needs the same notebook identity as manual play"
    )]
    fn run_automatic_if_due(
        &mut self,
        now: Instant,
        ctx: &Context,
        variables: &ShellVariables,
        executor: &CloudTerrastodonExecutor,
        cache: &GuiWorkCache,
        tracker: &AppWorkTracker,
        notebook_id: &str,
        human_profile: &CommandProfile,
        decision_log: &OperationAuthorizationDecisionLog,
    ) {
        let Some(due) = self.auto_run_due else { return };
        if now < due {
            ctx.request_repaint_after(due.duration_since(now));
            return;
        }
        self.auto_run_due = None;
        if self.is_running() || self.needs_response() {
            return;
        }
        // Check the plan before scheduling work. Parsing failures while editing
        // belong to the cell, independently of background execution diagnostics.
        let expression = self
            .source
            .parse::<CloudTerrastodonShellExpression>()
            .and_then(|mut expression| {
                let read_only = expression.is_read_only_with_variables(variables)?;
                Ok(read_only.then_some(expression))
            });
        match expression {
            Ok(Some(expression)) => {
                let caller = self.cell_caller(notebook_id, executor.caller());
                let scope = executor
                    .scope_context()
                    .clone()
                    .with_notebook_id(notebook_id)
                    .with_cell_id(self.cell_uuid.to_string())
                    .with_surface(ExpressionSurface::NotebookCell);
                let executor = executor.with_scope_context(scope).with_caller(caller);
                if let Err(error) = self.start_expression(
                    expression,
                    ctx,
                    variables,
                    &executor,
                    cache,
                    tracker,
                    NotebookAdmission::Automatic(human_profile.clone(), decision_log.clone()),
                ) {
                    self.error = Some(capture_gui_failure(error, "Shell cell could not start"));
                }
            }
            Ok(None) => {}
            Err(error) => self.error = Some(DiagnosticReport::new(error)),
        }
    }

    fn take_shortcuts(ui: &Ui, editor_id: Id) -> (bool, bool) {
        let mut run = false;
        let mut advance = false;
        if ui.memory(|memory| memory.has_focus(editor_id)) {
            ui.input_mut(|input| {
                input.events.retain(|event| {
                    let Event::Key {
                        key: Key::Enter,
                        pressed: true,
                        repeat,
                        modifiers,
                        ..
                    } = event
                    else {
                        return true;
                    };
                    let next = modifiers.matches_exact(Modifiers::SHIFT);
                    let stay = modifiers.matches_exact(Modifiers::CTRL) && !modifiers.mac_cmd;
                    if !next && !stay {
                        return true;
                    }
                    if !repeat {
                        run = true;
                        advance |= next;
                    }
                    false
                });
            });
        }
        (run, advance)
    }

    fn review(&mut self, variables: &ShellVariables) -> Result<bool> {
        let expression = self.source.parse::<CloudTerrastodonShellExpression>()?;
        let Some(stages) = expression.review_notebook_with_variables(variables)? else {
            return Ok(false);
        };
        self.review = Some(
            stages
                .into_iter()
                .filter(|stage| stage.will_execute)
                .map(|stage| stage.invocation)
                .collect(),
        );
        self.last_layout = None;
        Ok(true)
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "Authorization evaluation uses explicit notebook scope, profile, decision log, and execution handles"
    )]
    pub(crate) fn authorize_and_start(
        &mut self,
        ctx: &Context,
        variables: &ShellVariables,
        executor: &CloudTerrastodonExecutor,
        _cache: &GuiWorkCache,
        _tracker: &AppWorkTracker,
        notebook_id: &str,
        human_profile: &CommandProfile,
        decision_log: &OperationAuthorizationDecisionLog,
        advance: bool,
    ) -> Result<bool> {
        let scope_context = OperationAuthorizationScopeContext::default()
            .with_notebook_id(notebook_id)
            .with_cell_id(self.cell_uuid.to_string())
            .with_new_cell_run(cloud_terrastodon_ctmp::digest(self.source.as_bytes()));
        self.authorize_in_run(
            ctx,
            variables,
            executor,
            scope_context,
            human_profile,
            decision_log,
            advance,
        )
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "Reuse the reviewed run identity when resuming a manual notebook play"
    )]
    pub(crate) fn authorize_in_run(
        &mut self,
        ctx: &Context,
        variables: &ShellVariables,
        executor: &CloudTerrastodonExecutor,
        scope_context: OperationAuthorizationScopeContext,
        human_profile: &CommandProfile,
        decision_log: &OperationAuthorizationDecisionLog,
        advance: bool,
    ) -> Result<bool> {
        let caller = self.cell_caller(
            scope_context
                .notebook_id
                .as_deref()
                .ok_or_else(|| eyre::eyre!("Missing notebook identity"))?,
            executor.caller(),
        );
        let mut scope_context = scope_context.with_surface(ExpressionSurface::NotebookCell);
        scope_context.thread_id = caller.chat_id().map(str::to_owned);
        let authorized_executor = executor
            .with_scope_context(scope_context.clone())
            .with_caller(caller.clone());
        let source = self.source.clone();
        let mut variables = variables.clone();
        if !authorized_executor.caller().is_human() {
            variables.restrict_for_agent();
        }
        let human_profile = human_profile.clone();
        let agent_profile_id = self.agent_profile_id.clone();
        let approval_store = AuthorizationSession::observe(
            ctx,
            AgentApprovalStore::for_demo_scope(executor.account_scope().map(|s| s.account_id())),
        );
        let history = approval_store.history();
        let decision_log = decision_log.clone();
        let started_at = Instant::now();
        let cancellation = CancellationToken::new();
        let preflight_cancellation = cancellation.clone();
        let logs = NotebookCellLogs::new(self.last_log_cursor);
        let span = logs.span(self.id);
        self.auto_run_due = None;
        self.clear_result();
        self.permissions = None;
        self.logs = Some(logs);
        let receiver = crate::background_load::launch_context(ctx, move || {
            preflight_cancellation.with_scope(|preflight_scope| {
                span.in_scope(|| {
                    let preflight_started = Instant::now();
                    let expression = source.parse::<CloudTerrastodonShellExpression>()?;
                    // Agent review happens during preparation, after canonicalization but
                    // before account resolution. Asking here would review raw aliases.
                    let stages = expression
                        .review_notebook_with_variables(&variables)?
                        .unwrap_or_default();
                    preflight_scope.bail_if_cancelled()?;
                    let stage_count = stages.len();
                    let now = Timestamp::now();
                    let preflight = NotebookCellPermissions::evaluate_preflight(
                        stages,
                        &caller,
                        &authorized_executor,
                        &human_profile,
                        agent_profile_id.as_ref(),
                        &approval_store,
                        &decision_log,
                        &history,
                        now,
                        false,
                    )?;
                    preflight_scope.bail_if_cancelled()?;
                    let ready_expression =
                        if preflight.asking_stages.is_empty() && preflight.denial_error.is_none() {
                            Some(source.parse::<CloudTerrastodonShellExpression>()?)
                        } else {
                            None
                        };
                    tracing::debug!(
                        stage_count,
                        asking = preflight.asking_stages.len(),
                        denied = preflight.denial_error.is_some(),
                        elapsed_ms = preflight_started.elapsed().as_millis() as u64,
                        "Notebook cell preflight completed"
                    );
                    let mut approval = NotebookCellApproval::new(
                        preflight.asking_stages,
                        &caller,
                        advance,
                        preflight.ask_reason,
                        scope_context,
                        false,
                    );
                    approval.permissions = preflight.permissions;
                    approval.denied = preflight.denial_error;
                    Ok((approval, source, caller, ready_expression))
                })
            })
        });
        self.checking = Some(NotebookCellPreflight::new(
            receiver,
            started_at,
            cancellation,
        ));
        ctx.request_repaint();
        Ok(false)
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "Reviewed execution forwards explicit notebook authorization and execution handles"
    )]
    fn start_reviewed_authorized(
        &mut self,
        ctx: &Context,
        variables: &ShellVariables,
        executor: &CloudTerrastodonExecutor,
        cache: &GuiWorkCache,
        tracker: &AppWorkTracker,
        notebook_id: &str,
        human_profile: &CommandProfile,
        decision_log: &OperationAuthorizationDecisionLog,
        trust: bool,
        advance: bool,
    ) -> Result<bool> {
        if trust {
            self.trust();
        } else {
            self.review_caller = None;
            self.review = None;
            self.advance_after_review = false;
            self.last_layout = None;
        }
        self.authorize_and_start(
            ctx,
            variables,
            executor,
            cache,
            tracker,
            notebook_id,
            human_profile,
            decision_log,
            advance,
        )
    }

    #[cfg(test)]
    pub(crate) fn start(
        &mut self,
        ctx: &Context,
        variables: &ShellVariables,
        executor: &CloudTerrastodonExecutor,
        cache: &GuiWorkCache,
        tracker: &AppWorkTracker,
    ) -> Result<()> {
        let expression = self.source.parse::<CloudTerrastodonShellExpression>()?;
        self.start_expression(
            expression,
            ctx,
            variables,
            executor,
            cache,
            tracker,
            NotebookAdmission::Test,
        )
    }

    #[cfg(test)]
    fn start_reviewed(
        &mut self,
        ctx: &Context,
        variables: &ShellVariables,
        executor: &CloudTerrastodonExecutor,
        cache: &GuiWorkCache,
        tracker: &AppWorkTracker,
        trust: bool,
    ) -> Result<()> {
        self.start(ctx, variables, executor, cache, tracker)?;
        if trust {
            self.trust();
        }
        Ok(())
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "Pass the expression, evaluation mode, workspace, and job handles directly"
    )]
    fn start_expression(
        &mut self,
        expression: CloudTerrastodonShellExpression,
        ctx: &Context,
        variables: &ShellVariables,
        executor: &CloudTerrastodonExecutor,
        cache: &GuiWorkCache,
        tracker: &AppWorkTracker,
        admission: NotebookAdmission,
    ) -> Result<()> {
        self.start_expression_with(
            expression,
            ctx,
            variables,
            executor,
            cache,
            tracker,
            admission,
            Instant::now(),
            None,
        )
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "Pass the expression, evaluation mode, workspace, timing, logs, and job handles directly"
    )]
    fn start_expression_with(
        &mut self,
        expression: CloudTerrastodonShellExpression,
        ctx: &Context,
        variables: &ShellVariables,
        executor: &CloudTerrastodonExecutor,
        cache: &GuiWorkCache,
        tracker: &AppWorkTracker,
        admission: NotebookAdmission,
        started_at: Instant,
        existing_logs: Option<NotebookCellLogs>,
    ) -> Result<()> {
        let (send, pending) = oneshot::channel();
        let (events, event_receiver) = mpsc::unbounded_channel();
        let automatic = matches!(admission, NotebookAdmission::Automatic(..));
        let capture_trace = self.trace_enabled && executor.caller().is_human();
        let agent_profile_id = self.agent_profile_id.clone();
        let (prompts, receiver) = mpsc::unbounded_channel();
        let job_executor = executor.clone();
        let cache = cache.clone();
        let mut variables = variables.clone();
        if !job_executor.caller().is_human() {
            variables.restrict_for_agent();
        }
        let job_ctx = ctx.clone();
        let command = self.source.clone();
        let store = AuthorizationSession::observe(
            ctx,
            AgentApprovalStore::for_demo_scope(executor.account_scope().map(|s| s.account_id())),
        );
        let logs = existing_logs.unwrap_or_else(|| NotebookCellLogs::new(self.last_log_cursor));
        let span = logs.span(self.id);
        let cancellation = tracker.spawn_cooperative(
            executor.cancellation(),
            &Handle::current(),
            "Run shell cell".to_owned(),
            async move |scope| {
                let ctx = job_ctx;
                let result = async {
                    let run_started = Instant::now();
                    tracing::debug!(automatic, "Starting notebook cell execution");
                    let executor = job_executor.with_cancellation_scope(scope);
                    let agent_profile_for_preflight = agent_profile_id.clone();
                    let agent = if !executor.caller().is_human()
                        || expression.notebook_agent_access()? != NotebookAgentAccess::None
                    {
                        let id = agent_profile_id
                            .ok_or_else(|| eyre!("Missing notebook agent profile"))?;
                        let log = match &admission {
                            NotebookAdmission::Manual(_, log)
                            | NotebookAdmission::Automatic(_, log) => log.clone(),
                            #[cfg(test)]
                            NotebookAdmission::Test => {
                                OperationAuthorizationDecisionLog::in_memory()
                            }
                        };
                        Some(AgentCommandPolicy::new(
                            id,
                            store.clone(),
                            log.for_job(executor.cancellation()),
                        ))
                    } else {
                        None
                    };
                    variables.rule_profile = match &admission {
                        NotebookAdmission::Manual(profile, _)
                        | NotebookAdmission::Automatic(profile, _) => profile.id.clone(),
                        #[cfg(test)]
                        NotebookAdmission::Test => CommandProfileId::default(),
                    };
                    if let NotebookAdmission::Automatic(profile, log) = &admission {
                        match command
                            .parse::<CloudTerrastodonShellExpression>()
                            .and_then(|parsed| parsed.review_notebook_with_variables(&variables))
                        {
                            Ok(Some(stages)) => {
                                match NotebookCellPermissions::evaluate_automatic_async(
                                    stages,
                                    executor.caller(),
                                    &executor,
                                    profile,
                                    agent_profile_for_preflight.as_ref(),
                                    &store,
                                    log,
                                    Timestamp::now(),
                                )
                                .await
                                {
                                    Ok(report) => {
                                        let _ = events
                                            .send(NotebookCellEvent::PermissionsPreflight(report));
                                    }
                                    Err(error) => {
                                        tracing::warn!(
                                            %error,
                                            "Automatic notebook permission preflight evaluation failed"
                                        );
                                    }
                                }
                            }
                            Ok(None) => {}
                            Err(error) => {
                                tracing::warn!(
                                    %error,
                                    "Automatic notebook stage inspection failed during permission preflight"
                                );
                            }
                        }
                    }
                    let executor = match admission {
                        NotebookAdmission::Manual(profile, log) => {
                            let mut policy = NotebookAuthorizationPolicy::new(
                                CommandProfilePolicy::new(
                                    profile,
                                    Vec::new(),
                                    log.for_job(executor.cancellation()),
                                )
                                .with_history(store.history()),
                                ctx.clone(),
                                prompts,
                                executor.cancellation().clone(),
                            )
                            .with_permission_events(events.clone());
                            policy.agent = agent;
                            executor.with_authorization_policy(Arc::new(policy))
                        }
                        NotebookAdmission::Automatic(profile, log) => executor
                            .with_authorization_policy(Arc::new(
                                automatic_notebook_policy::AutomaticNotebookPolicy {
                                    agent,
                                    human: CommandProfilePolicy::new(
                                        profile,
                                        Vec::new(),
                                        log.for_job(executor.cancellation()),
                                    )
                                    .with_history(store.history()),
                                    events: Some(events.clone()),
                                },
                            )),
                        #[cfg(test)]
                        NotebookAdmission::Test => executor,
                    };
                    let job_executor = cache.job_executor(&executor)?;
                    let prepared = expression
                        .prepare_notebook_with_variables(&job_executor, Some(&variables), automatic)
                        .await?;
                    tracing::debug!(
                        elapsed_ms = run_started.elapsed().as_millis() as u64,
                        "Prepared notebook cell"
                    );
                    variables.retain_stream_inputs(&prepared);
                    variables.begin_tracking_assignments();
                    let names = prepared
                        .assigned_variable_names()
                        .map(str::to_owned)
                        .collect::<BTreeSet<_>>();
                    let removals = prepared.unset_variable_names();
                    let background = prepared.is_background();
                    if automatic && background {
                        bail!("Background work requires an explicit run");
                    }
                    if background && names.len() > 1 {
                        bail!("Use a separate cell for each background assignment");
                    }
                    // Row projections can materialize as Vec<Value>, losing their field types.
                    let planned_shape = prepared.output_shape().cloned();
                    let invocation = async {
                        if !job_executor.caller().is_human() {
                            eyre::ensure!(
                                names.is_empty() && removals.is_empty(),
                                "Agent runs cannot change human notebook variables"
                            );
                            prepared
                                .invoke_with_variables(&job_executor, &variables)
                                .await
                        } else if automatic {
                            prepared
                                .invoke_with_variables(&job_executor, &variables)
                                .await
                        } else {
                            let pauses = events.clone();
                            let requests = events.clone();
                            let request_ctx = ctx.clone();
                            let picks = events.clone();
                            let pick_ctx = ctx.clone();
                            let stream_events = events.clone();
                            let pause_ctx = ctx.clone();
                            let stream_ctx = ctx.clone();
                            let binding = names.first().cloned().filter(|_| background);
                            let invocation =
                                prepared.invoke_with_variables_mut(&job_executor, &mut variables);
                            let invocation = cloud_terrastodon_shell::with_solicit_handler(
                                move |request| {
                                    let (input, receiver) =
                                        notebook_input::NotebookInput::new(request);
                                    let _ = requests.send(NotebookCellEvent::Solicit(input));
                                    request_ctx.request_repaint();
                                    receiver
                                },
                                invocation,
                            );
                            let invocation = cloud_terrastodon_shell::with_pick_handler(
                                move |request| {
                                    let (picker, receiver) =
                                        notebook_picker::NotebookPicker::new(request);
                                    let _ = picks.send(NotebookCellEvent::Pick(Box::new(picker)));
                                    pick_ctx.request_repaint();
                                    receiver
                                },
                                invocation,
                            );
                            cloud_terrastodon_shell::with_pause_handler(
                                move |label| {
                                    let (resume, response) = oneshot::channel();
                                    let _ = pauses.send(NotebookCellEvent::Pause { label, resume });
                                    pause_ctx.request_repaint();
                                    response
                                },
                                cloud_terrastodon_shell::with_stream_handler(
                                    move |value| {
                                        let _ = stream_events.send(NotebookCellEvent::Stream {
                                            background,
                                            binding: binding.clone(),
                                            value,
                                        });
                                        stream_ctx.request_repaint();
                                    },
                                    invocation,
                                ),
                            )
                            .await
                        }
                    };
                    let output = if capture_trace {
                        let (result, trace) = ShellPipelineTrace::capture(invocation).await;
                        let _ = events.send(NotebookCellEvent::Trace(trace));
                        result?
                    } else {
                        invocation.await?
                    };
                    job_executor.cancellation().bail_if_cancelled()?;
                    let mut output = NotebookCellOutput::new(output, job_executor.cancellation())?;
                    output.planned_shape = planned_shape;
                    tracing::debug!(
                        elapsed_ms = run_started.elapsed().as_millis() as u64,
                        "Completed notebook cell execution"
                    );
                    let mut assignments = Vec::new();
                    let mut removals = Vec::new();
                    for name in variables.changed_bindings() {
                        match variables.get(name) {
                            Some(value) if !background => assignments.push((name.clone(), value.clone_value())),
                            // Background producers publish their handles separately.
                            Some(_) => {}
                            None => removals.push(name.clone()),
                        }
                    }
                    Ok(NotebookCellRun {
                        command,
                        output,
                        assignments,
                        removals,
                    })
                }
                .instrument(span)
                .await;
                let _ = send.send(result);
                ctx.request_repaint();
                Ok(())
            },
        )?;
        self.logs = Some(logs);
        self.runtime_approval = None;
        self.runtime_approvals = Some(receiver);
        self.events = Some(event_receiver);
        self.last_execution_summary = None;
        self.pending = Some(NotebookCellExecution::with_started_at(
            executor.origin(),
            pending,
            cancellation,
            automatic,
            started_at,
        ));
        self.auto_run_due = None;
        self.review_caller = None;
        self.review = None;
        self.advance_after_review = false;
        self.pending_approval = None;
        self.clear_result();
        self.output_revision += 1;
        ctx.request_repaint();
        Ok(())
    }
}

#[cfg(test)]
fn test_read_profile() -> Result<CommandProfile> {
    Ok(CommandProfile {
        rules: vec![cloud_terrastodon_shell::ShellRuleEntry {
            revision: None,
            id: "reads".parse()?,
            expression: "if { $request.read_only | is true } { permit }".parse()?,
        }],
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notebook_workspace::NotebookWorkspace;
    use cloud_terrastodon_app::CliOutput;
    use cloud_terrastodon_cache::WorkCache;
    use cloud_terrastodon_execution::AnonymousAuthenticationProvider;
    use cloud_terrastodon_shell::ShellNotebookCell;
    use eframe::egui::RawInput;
    use eframe::egui::Shape;
    use std::sync::Arc;
    use std::time::Duration;

    #[test]
    fn stream_pause_ignores_stale_click_and_responds_once() {
        use eframe::egui::PointerButton;
        let context = Context::default();
        let label = "Continue to stop listening";
        let draw = |cell: &mut NotebookCell, events| {
            let mut frame = context.run_ui(
                RawInput {
                    events,
                    ..Default::default()
                },
                |ui| cell.show_pause(ui),
            );
            frame.textures_delta.clear();
            frame
        };
        let mut cell = NotebookCell::new(1, false, "pause".into(), NotebookCellTrust::Trusted);
        let (resume, mut first) = oneshot::channel();
        cell.pause = Some((label.into(), resume));
        let frame = draw(&mut cell, Vec::new());
        let button = frame
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                Shape::Text(text) if text.galley.text() == label => {
                    Some(text.visual_bounding_rect().center())
                }
                _ => None,
            })
            .unwrap();
        let click = |cell: &mut NotebookCell, pressed| {
            draw(
                cell,
                vec![
                    Event::PointerMoved(button),
                    Event::PointerButton {
                        pos: button,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ],
            );
        };
        click(&mut cell, true);
        cell.clear_runtime();
        assert_eq!(first.try_recv(), Err(TryRecvError::Closed));
        cell.output_revision += 1;
        let (resume, mut second) = oneshot::channel();
        cell.pause = Some((label.into(), resume));
        click(&mut cell, false);
        assert_eq!(second.try_recv(), Err(TryRecvError::Empty));
        for _ in 0..2 {
            click(&mut cell, true);
            click(&mut cell, false);
        }
        assert_eq!(second.try_recv(), Ok(()));
        assert!(cell.pause.is_none());
    }

    async fn published_stream() -> Result<PublishedStream> {
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                );
                let plan = "echo hello | background"
                    .parse::<CloudTerrastodonShellExpression>()?
                    .prepare_notebook(&executor)
                    .await?;
                let (tx, mut rx) = mpsc::unbounded_channel();
                cloud_terrastodon_shell::with_stream_handler(
                    move |stream| {
                        let _ = tx.send(stream);
                    },
                    plan.invoke_with_variables(&executor, &ShellVariables::default()),
                )
                .await?;
                eyre::Ok(rx.try_recv()?)
            })
            .await
    }

    #[tokio::test]
    async fn stream_stop_run_all_releases_foreground_and_leaves_background_running() {
        let mut cells = vec![
            NotebookCell::new(
                1,
                false,
                "listen | background".into(),
                NotebookCellTrust::Trusted,
            ),
            NotebookCell::new(2, false, "pause".into(), NotebookCellTrust::Trusted),
        ];
        let mut run = crate::notebook_run_all::NotebookRunAll::default();
        run.start(&cells);
        assert_eq!(run.poll(&mut cells), Some(0));
        let (_producer, completion) = oneshot::channel();
        cells[0].pending = Some(NotebookCellExecution::new(
            ExecutionOrigin::User,
            completion,
            CancellationToken::new(),
            false,
        ));
        cells[0].background_admitted = true;
        let live_voice = include_str!("../assets/live-voice.notebook.json");
        assert!(!live_voice.contains("ornith-1.5:9b"));
        assert!(!live_voice.contains("YOUR_INSTALLED_MODEL"));
        assert!(live_voice.contains("ollama model list | pick"));
        cells[0].live_output = Some(published_stream().await.unwrap());
        let (tx, rx) = mpsc::unbounded_channel();
        cells[0].runtime_approvals = Some(rx);
        cells[0].detach();
        assert!(cells[0].live_output.is_some() && !tx.is_closed());
        run.track(cells[0].cell_uuid, 0);
        run.start(&cells);
        assert_eq!(run.poll(&mut cells), Some(1));
        let foreground = cells[1].begin_test_run();
        run.track(cells[1].cell_uuid, 0);
        run.stop(&mut cells, "Stop".into(), true);
        assert!(!run.running());
        assert!(foreground.is_cancelled());
        assert!(
            !cells[0]
                .pending
                .as_ref()
                .unwrap()
                .cancellation
                .is_cancelled()
        );
    }

    #[tokio::test]
    async fn stream_run_all_waits_for_binding_then_interrupts_pause_on_late_failure() {
        let mut cells = vec![
            NotebookCell::new(1, true, "# Voice".into(), NotebookCellTrust::Trusted),
            NotebookCell::new(
                2,
                false,
                "$heard = listen | background".into(),
                NotebookCellTrust::Trusted,
            ),
            NotebookCell::new(3, false, "pause".into(), NotebookCellTrust::Trusted),
            NotebookCell::new(4, false, "echo later".into(), NotebookCellTrust::Trusted),
        ];
        let mut run = crate::notebook_run_all::NotebookRunAll::default();
        let mut variables = ShellVariables::default();
        run.start(&cells);
        assert_eq!(run.poll(&mut cells), Some(1));
        let (producer, completion) = oneshot::channel();
        cells[1].pending = Some(NotebookCellExecution::new(
            ExecutionOrigin::User,
            completion,
            CancellationToken::new(),
            false,
        ));
        cells[1].output_revision = 1;
        run.track(cells[1].cell_uuid, 1);
        assert!(run.poll(&mut cells).is_none());
        let (events, rx) = mpsc::unbounded_channel();
        cells[1].events = Some(rx);
        assert!(
            events
                .send(NotebookCellEvent::Stream {
                    background: true,
                    binding: Some("heard".into()),
                    value: published_stream().await.unwrap(),
                })
                .is_ok()
        );
        assert!(cells[1].poll_run(&mut variables).is_none());
        assert!(variables.get("heard").is_some());
        assert_eq!(run.poll(&mut cells), Some(2));
        let (_wait, response) = oneshot::channel();
        cells[2].pending = Some(NotebookCellExecution::new(
            ExecutionOrigin::User,
            response,
            CancellationToken::new(),
            false,
        ));
        cells[2].output_revision = 1;
        let (resume, mut resumed) = oneshot::channel();
        cells[2].pause = Some(("Continue".into(), resume));
        run.track(cells[2].cell_uuid, 1);
        assert!(run.poll(&mut cells).is_none());
        assert_eq!(resumed.try_recv(), Err(TryRecvError::Empty));
        drop(producer);
        assert!(!cells[1].poll_run(&mut variables).unwrap().succeeded);
        assert!(run.poll(&mut cells).is_none());
        assert!(!run.running());
        assert_eq!(resumed.try_recv(), Err(TryRecvError::Closed));
        assert!(
            cells[2]
                .pending
                .as_ref()
                .unwrap()
                .cancellation
                .is_cancelled()
        );
    }

    #[tokio::test]
    async fn stream_completion_preserves_newer_variable_bindings() -> Result<()> {
        let mut variables = ShellVariables::default();
        let mut cell = NotebookCell::new(
            1,
            false,
            "$heard = listen | background".into(),
            NotebookCellTrust::Trusted,
        );
        let (events, rx) = mpsc::unbounded_channel();
        let (producer, completion) = oneshot::channel();
        cell.events = Some(rx);
        cell.pending = Some(NotebookCellExecution::new(
            ExecutionOrigin::User,
            completion,
            CancellationToken::new(),
            false,
        ));
        assert!(
            events
                .send(NotebookCellEvent::Stream {
                    background: true,
                    binding: Some("heard".into()),
                    value: published_stream().await?,
                })
                .is_ok()
        );
        assert!(cell.poll_run(&mut variables).is_none());
        variables.set("heard", CliOutput::facet(2_u32))?;
        assert!(
            producer
                .send(Ok(NotebookCellRun {
                    command: cell.source.clone(),
                    output: NotebookCellOutput::preview(CliOutput::facet(1_u32), false),
                    assignments: vec![("heard".into(), CliOutput::facet(1_u32))],
                    removals: Vec::new(),
                }))
                .is_ok()
        );
        assert!(cell.poll_run(&mut variables).unwrap().succeeded);
        assert_eq!(
            variables
                .get("heard")
                .unwrap()
                .peek_facet()
                .unwrap()
                .get::<u32>()?,
            &2
        );
        Ok(())
    }

    #[test]
    fn stream_run_all_stops_on_review_dismissal_and_queued_edits() {
        let mut cells = vec![
            NotebookCell::new(1, false, "echo first".into(), NotebookCellTrust::Trusted),
            NotebookCell::new(2, false, "echo last".into(), NotebookCellTrust::Trusted),
        ];
        let mut run = crate::notebook_run_all::NotebookRunAll::default();
        run.start(&cells);
        assert_eq!(run.poll(&mut cells), Some(0));
        cells[0].review = Some(Vec::new());
        run.track(cells[0].cell_uuid, 1);
        assert!(run.poll(&mut cells).is_none());
        assert!(run.running());
        cells[0].review = None;
        assert!(run.poll(&mut cells).is_none());
        assert!(!run.running());

        run.start(&cells);
        assert_eq!(run.poll(&mut cells), Some(0));
        cells[0].pending_approval = Some(NotebookCellApproval::new(
            Vec::new(),
            &CallerPrincipal::Human,
            false,
            None,
            OperationAuthorizationScopeContext::default(),
            false,
        ));
        run.track(cells[0].cell_uuid, 1);
        assert!(run.poll(&mut cells).is_none());
        assert!(run.running());
        cells[0].pending_approval = None;
        assert!(run.poll(&mut cells).is_none());
        assert!(!run.running());

        run.start(&cells);
        assert_eq!(run.poll(&mut cells), Some(0));
        cells[0].output_revision = 1;
        cells[0].completed_revision = Some(1);
        run.track(cells[0].cell_uuid, 1);
        cells[1].source = "echo edited".into();
        assert!(run.poll(&mut cells).is_none());
        assert!(!run.running());
    }

    #[tokio::test]
    async fn notebook_review_distinguishes_running_once_and_trusting_the_cell() -> Result<()> {
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                );
                let tracker = AppWorkTracker::new();
                let ctx = Context::default();
                let mut workspace = NotebookWorkspace::default();
                workspace.append_notebook(vec![ShellNotebookCell::Code("echo imported".into())]);
                assert_eq!(
                    workspace.cells[1].trust,
                    NotebookCellTrust::UntrustedImported
                );

                let mut cell =
                    NotebookCell::new(1, false, String::new(), NotebookCellTrust::Trusted);
                let edit = |cell: &mut NotebookCell, events| {
                    let mut output = ctx.run_ui(
                        RawInput {
                            events,
                            ..Default::default()
                        },
                        |ui| {
                            let editor = ui.make_persistent_id("review-editor");
                            ui.memory_mut(|memory| memory.request_focus(editor));
                            cell.show_source(ui, editor);
                        },
                    );
                    output.textures_delta.clear();
                };
                let backspace = || Event::Key {
                    key: Key::Backspace,
                    physical_key: Some(Key::Backspace),
                    pressed: true,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                };
                edit(&mut cell, vec![Event::Text("echo typed".into())]);
                assert!(!cell.needs_review());
                edit(&mut cell, vec![Event::Paste(" and pasted".into())]);
                assert_eq!(cell.trust, NotebookCellTrust::UntrustedClipboard);

                for trust in [false, true] {
                    assert!(cell.review(&workspace.variables)?);
                    cell.start_reviewed(
                        &ctx,
                        &workspace.variables,
                        &executor,
                        &GuiWorkCache::CallerOwned,
                        &tracker,
                        trust,
                    )?;
                    let completed = tokio::time::timeout(Duration::from_secs(10), async {
                        while cell.pending.is_some() {
                            tokio::task::yield_now().await;
                            cell.poll_run(&mut workspace.variables);
                        }
                    })
                    .await;
                    if let Err(error) = completed {
                        tracker.finish(executor.cancellation()).await?;
                        return Err(error.into());
                    }
                    assert!(cell.output.is_some());
                    let previous_source = cell.source.clone();
                    edit(&mut cell, vec![Event::Paste(String::new()), backspace()]);
                    assert_ne!(cell.source, previous_source);
                    assert_eq!(cell.needs_review(), !trust);
                    assert_eq!(cell.auto_run_due.is_some(), trust);
                }

                edit(&mut cell, vec![Event::Paste(" new paste".into())]);
                assert_eq!(cell.trust, NotebookCellTrust::UntrustedClipboard);
                assert!(cell.auto_run_due.is_none());
                tracker.finish(executor.cancellation()).await?;
                Ok(())
            })
            .await
    }

    #[test]
    fn notebook_trust_all_clears_review_without_running_or_trusting_future_imports() -> Result<()> {
        let mut workspace = NotebookWorkspace::default();
        workspace.append_notebook(vec![ShellNotebookCell::Code("echo imported".into())]);
        let pasted = &mut workspace.cells[0];
        pasted.source = "echo pasted".to_owned();
        pasted.trust = NotebookCellTrust::UntrustedClipboard;
        assert!(pasted.review(&workspace.variables)?);

        workspace.trust_all_cells();

        for cell in &workspace.cells {
            assert!(!cell.needs_review());
            assert!(cell.review.is_none());
            assert!(cell.pending.is_none());
            assert!(cell.auto_run_due.is_none());
        }

        workspace.append_notebook(vec![ShellNotebookCell::Code("echo imported later".into())]);
        assert_eq!(
            workspace.cells[2].trust,
            NotebookCellTrust::UntrustedImported
        );
        Ok(())
    }

    #[test]
    fn notebook_result_shape_opens_independently_of_the_result() -> Result<()> {
        use eframe::egui::PointerButton;
        CancellationToken::new().with_scope(|scope| {
            let mut cell =
                NotebookCell::new(1, false, "echo example".into(), NotebookCellTrust::Trusted);
            cell.output = Some(NotebookCellOutput::new(
                CliOutput::facet(String::from("example")),
                &scope,
            )?);
            cell.result_expansion = Some(false);
            let context = Context::default();
            context.global_style_mut(|style| style.animation_time = 0.0);
            let mut draw = |events| {
                let mut frame = context.run_ui(
                    RawInput {
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        let id = ui.make_persistent_id("height");
                        cell.show_result(ui, id, false, &scope, |_, _| {});
                    },
                );
                frame.textures_delta.clear();
                frame
                    .shapes
                    .into_iter()
                    .filter_map(|s| match s.shape {
                        Shape::Text(text) => Some((
                            text.galley.text().to_owned(),
                            text.visual_bounding_rect().center(),
                        )),
                        _ => None,
                    })
                    .collect::<Vec<_>>()
            };
            let collapsed = draw(vec![]);
            assert!(!collapsed.iter().any(|(label, _)| label.contains("String")));
            let pos = collapsed
                .iter()
                .find(|(label, _)| label == "Result shape")
                .unwrap()
                .1;
            for pressed in [true, false] {
                draw(vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ]);
            }
            let expanded = draw(vec![]);
            for tab in ["Rich", "Tree", "JSON", "Facet Pretty", "Text"] {
                assert!(
                    expanded.iter().any(|(label, _)| label == tab),
                    "{expanded:?}"
                );
            }
            assert!(
                expanded.iter().any(|(label, _)| label.contains("String")),
                "{expanded:?}"
            );
            assert!(!expanded.iter().any(|(label, _)| label == "example"));
            assert_eq!(cell.source, "echo example");
            Ok(())
        })
    }

    #[test]
    fn notebook_can_collapse_and_reopen_all_result_panels() -> Result<()> {
        CancellationToken::new().with_scope(|scope| {
            let mut workspace = NotebookWorkspace::default();
            workspace.add_cell(false);
            let labels = ["First result body", "Second result body", "Copy cell and error"];
            for (cell, label) in workspace.cells.iter_mut().zip(labels) {
                cell.output = Some(NotebookCellOutput::new(CliOutput::facet(label), &scope)?);
            }
            workspace.add_cell(false);
            let failed = workspace.cells.last_mut().unwrap();
            failed.error = Some(DiagnosticReport::new(eyre!("failed cell")));
            failed.sync_result(workspace.id, &workspace.variables);
            let context = Context::default();
            context.global_style_mut(|style| style.animation_time = 0.0);
            let count_drawn_results = |workspace: &mut NotebookWorkspace| {
                let mut frame = context.run_ui(RawInput::default(), |ui| {
                    for cell in &mut workspace.cells {
                        ui.push_id(cell.id, |ui| {
                            let resize_id = ui.make_persistent_id("result-height");
                            cell.show_result(ui, resize_id, false, &scope, |_, _| {});
                        });
                    }
                });
                frame.textures_delta.clear();
                frame.shapes.iter().filter(|clipped| {
                    matches!(&clipped.shape, Shape::Text(text) if labels.contains(&text.galley.text()))
                }).count()
            };
            assert_eq!(count_drawn_results(&mut workspace), 3);
            workspace.set_results_expanded(false);
            assert_eq!(count_drawn_results(&mut workspace), 0);
            workspace.set_results_expanded(true);
            assert_eq!(count_drawn_results(&mut workspace), 3);
            Ok(())
        })
    }

    #[tokio::test]
    async fn notebook_describes_nested_group_membership_without_clipboard_review() -> Result<()> {
        use crate::reflected_value::tests::selected_entra_group_fixture;
        use cloud_terrastodon_shell::ShellEntraGroupSelection;
        use cloud_terrastodon_shell::ShellShapeType;

        let (account, _) = selected_entra_group_fixture()?;
        let mut variables = ShellVariables::default();
        let name = variables.store(CliOutput::facet(ShellEntraGroupSelection::new(
            account,
            Vec::new(),
        )));
        let members = format!(
            "var show {name} | % {{ $0.groups | % {{ az ad group member list --group-id $_.id --tenant $0.tenant_id }} }}"
        );
        let mut cell = NotebookCell::new(
            1,
            false,
            format!("{members} | shape --depth 2"),
            NotebookCellTrust::UntrustedClipboard,
        );
        assert!(!cell.review(&variables)?);
        assert!(cell.needs_review());

        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                );
                let expression = cell.source.parse::<CloudTerrastodonShellExpression>()?;
                let plan = expression
                    .prepare_notebook_with_variables(&executor, Some(&variables), false)
                    .await?;
                assert!(!plan.needs_work_cache());
                assert_eq!(
                    plan.stages()
                        .iter()
                        .filter(|stage| stage.will_execute)
                        .map(|stage| stage.command.as_str())
                        .collect::<Vec<_>>(),
                    ["shape show"]
                );
                let output = plan.invoke_with_variables(&executor, &variables).await?;
                let types = output.peek_facet().unwrap().get::<Vec<ShellShapeType>>()?;
                assert_eq!(types[0].type_name, "Vec<Record>");
                assert_eq!(
                    types[1]
                        .members
                        .iter()
                        .map(|member| (member.name.as_str(), member.type_name.as_str()))
                        .collect::<Vec<_>>(),
                    [
                        ("key", "EntraGroup"),
                        ("value", "Vec<EntraDirectoryObject>")
                    ]
                );
                eyre::Ok(())
            })
            .await?;

        cell.source = members;
        assert!(cell.review(&variables)?);
        Ok(())
    }

    #[tokio::test]
    async fn nested_map_preserves_group_keys_and_structured_graph_members() -> Result<()> {
        use crate::reflected_value::tests::selected_entra_group_fixture;
        use cloud_terrastodon_azure::EntraDirectoryObject;
        use cloud_terrastodon_shell::ShellEntraGroupSelection;
        use cloud_terrastodon_shell::ShellMappedEntry;

        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                );
                let member: EntraDirectoryObject = facet_json::from_str(
                    r##"{"@odata.type":"#microsoft.graph.user","id":"40000000-0000-4000-8000-000000000004","displayName":"Selected member"}"##,
                )?;
                let (account, group) = selected_entra_group_fixture()?;
                let mut workspace = ShellVariables::default();
                workspace.set(
                    "selection",
                    CliOutput::facet(ShellEntraGroupSelection::new(account, vec![group.clone(), group])),
                )?;
                workspace.set("members", CliOutput::facet(vec![Arc::new(member)]))?;
                let output = "var show selection | % { $0.groups | % { var show members } }"
                    .parse::<CloudTerrastodonShellExpression>()?
                    .prepare_notebook(&executor).await?
                    .invoke_with_variables(&executor, &workspace).await?;
                let entries = output.peek_facet().unwrap().get::<Vec<ShellMappedEntry>>()?;
                assert_eq!(entries.len(), 2, "duplicate source keys retain both rows");
                for entry in entries {
                    let key = entry.key.as_object().unwrap();
                    assert_eq!(
                        key.get("displayName").unwrap().as_string().unwrap().as_str(),
                        "Selected group"
                    );
                    let value = entry.value.as_array().unwrap().get(0).unwrap().as_object().unwrap();
                    assert_eq!(
                        value.get("displayName").unwrap().as_string().unwrap().as_str(),
                        "Selected member"
                    );
                    assert_eq!(
                        value.get("@odata.type").unwrap().as_string().unwrap().as_str(),
                        "#microsoft.graph.user"
                    );
                }
                Ok(())
            }).await
    }

    #[test]
    fn preflight_rejects_invalid_bindings_before_execution() {
        use cloud_terrastodon_shell::preflight_notebook;
        for (program, expected) in [
            ("var show missing", "not been declared"),
            (
                "solicit extra as AzureDevOpsWorkItem; var show saved",
                "standalone",
            ),
            ("var show saved | select invalid_field", "invalid_field"),
            (
                "var show saved | select url | from string as AzureDevOpsWorkItemUrl | select org_id | select { az devops org show $_ --require-tenant }",
                "list or record",
            ),
        ] {
            let cells = [
                "solicit item as AzureDevOpsWorkItem",
                "var show item | var set saved",
                program,
            ]
            .map(|s| ShellNotebookCell::Code(s.into()));
            let error = preflight_notebook(&cells).expect_err(program);
            assert!(format!("{error:#}").contains(expected), "{error:#}");
        }
    }

    #[tokio::test]
    async fn group_access_notebook_compares_saved_work_item_and_group_snapshots() -> Result<()> {
        use crate::notebook_return::NotebookReturn;
        use crate::notebook_ui::GROUP_ACCESS_REVIEW_NOTEBOOK;
        use crate::portal_tab_id::PortalTabId;
        use crate::reflected_value::tests::selected_entra_group_fixture;
        use cloud_terrastodon_azure::EntraDirectoryObjectUser;
        use cloud_terrastodon_azure::EntraUserAddressResolution;
        use cloud_terrastodon_azure::EntraUserAddressResolutionStatus;
        use cloud_terrastodon_azure_devops::AzureDevOpsOrganizationUrl;
        use cloud_terrastodon_azure_devops::AzureDevOpsWorkItem;
        use cloud_terrastodon_azure_devops::TrackedAzureDevOpsOrganization;
        use cloud_terrastodon_shell::NotebookStore;
        use cloud_terrastodon_shell::ShellEntraGroupSelection;
        use cloud_terrastodon_shell::ShellMappedEntry;

        let notebook: Vec<ShellNotebookCell> = facet_json::from_str(GROUP_ACCESS_REVIEW_NOTEBOOK)?;
        let programs: Vec<String> = notebook
            .into_iter()
            .filter_map(|cell| match cell {
                ShellNotebookCell::Code(code) => Some(code),
                ShellNotebookCell::Markdown(_) => None,
            })
            .collect();
        assert_eq!(programs.len(), 19);
        let (inputs, programs) = programs.split_at(2);
        for program in programs {
            program
                .parse::<CloudTerrastodonShellExpression>()?
                .review_notebook()?;
        }
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                );
                let work_item: AzureDevOpsWorkItem = facet_json::from_str(
                    r#"{"id":31,"rev":2,"url":"https://dev.azure.com/example/_apis/wit/workitems/31","fields":{"Custom.MemberEmails":"<div><span>expected@example.invalid<br></span><div>expected&#64;example.invalid&nbsp;<br></div><span></span></div>","Custom.OwnerEmails":"actual@example.invalid\r\n\r\nactual@example.invalid"}}"#,
                )?;
                let (account, group) = selected_entra_group_fixture()?;
                let mut workspace = ShellVariables::default();
                let mut cells = inputs.iter().chain(&programs[..1]).enumerate()
                    .map(|(index,source)|NotebookCell::new(index as u64+1,false,source.clone(),NotebookCellTrust::Trusted))
                    .collect::<Vec<_>>();
                let tracker=AppWorkTracker::new();
                let ctx=Context::default();
                let mut batch=crate::notebook_run_all::NotebookRunAll::default();
                batch.start(&cells);
                for i in 0..2 {
                    assert_eq!(batch.poll(&mut cells),Some(i));
                    let cell=&mut cells[i];
                    let (revision,review)=cell.prepare_scheduled_run(&workspace)?;
                    assert!(!review);
                    batch.track(cell.cell_uuid,revision);
                    cell.start(&ctx,&workspace,&executor,&GuiWorkCache::CallerOwned,&tracker)?;
                    tokio::time::timeout(Duration::from_secs(10),async {
                        while cell.solicitation.is_none() && cell.has_task() {
                            cell.poll_run(&mut workspace);
                            tokio::task::yield_now().await;
                        }
                    }).await?;
                    assert!(cell.solicitation.is_some(),"{:?}",cell.error);
                }
                assert_eq!(batch.poll(&mut cells),None);
                let item=CliOutput::facet(Arc::new(work_item));
                let groups=CliOutput::facet(ShellEntraGroupSelection::new(account,vec![group]));
                assert!(!cells[0].solicitation.as_mut().unwrap().submit(&groups));
                let directory = tempfile::tempdir()?;
                let store = NotebookStore::new(directory.path().join("notebooks"));
                let notebook = store.create("Group access", ExecutionOrigin::User)?.id;
                let mut review = NotebookWorkspace::from_snapshot(
                    &ctx, store.snapshot(notebook, None)?,
                );
                review.cells = cells;
                review.variables = workspace;
                let links = review.cells.iter().take(2).map(|cell| {
                    NotebookReturn::new(
                        notebook,
                        cell.cell_uuid,
                        cell.solicitation.as_ref().unwrap(),
                        PortalTabId(7),
                        0, 0, 0,
                    )
                }).collect::<Vec<_>>();
                assert!(links[0].store(&mut review, groups.clone_value()).is_err());
                let first = links[1].store(&mut review, groups.clone_value())?;
                assert!(links[1].store(&mut review, groups.clone_value()).is_err());
                let second = links[0].store(&mut review, item.clone_value())?;
                assert_ne!(first, second);
                assert!(review.variables.get("work-item").is_none());
                assert!(review.variables.get("checked-groups").is_none());
                assert!(review.saved_variables.is_empty());
                let mut cells = std::mem::take(&mut review.cells);
                let mut workspace = std::mem::take(&mut review.variables);
                for i in [1, 0] {
                    let input = cells[i].solicitation.as_mut().unwrap();
                    input.validate_selection(&workspace);
                    let value = input.selected_value(&workspace).unwrap();
                    assert!(input.submit(value));
                    tokio::time::timeout(Duration::from_secs(10),async {
                        while cells[i].has_task() {
                            cells[i].poll_run(&mut workspace);
                            tokio::task::yield_now().await;
                        }
                    }).await?;
                    assert!(cells[i].error.is_none(),"{:?}",cells[i].error);
                    assert_eq!(batch.poll(&mut cells),if i==0 {Some(2)} else {None});
                }
                tracker.finish(executor.cancellation()).await?;
                let run = async |program: &str, workspace: &mut ShellVariables| {
                    program.parse::<CloudTerrastodonShellExpression>()?
                        .prepare_notebook(&executor).await?
                        .invoke_with_variables_mut(&executor, workspace).await
                };
                for (program, (name, address)) in programs.iter().zip([
                    ("member-emails", "expected@example.invalid"),
                    ("owner-emails", "actual@example.invalid"),
                ]) {
                    run(program, &mut workspace).await?;
                    let emails = workspace.get(name).unwrap().peek_facet().unwrap();
                    let json = facet_json::peek_to_string(emails)?;
                    assert_eq!(facet_json::from_str::<Vec<String>>(&json)?, [address]);
                }
                let identity = run(
                    "var show checked-groups | select { echo $0.account.account_id.0 $0.tenant_id $0.account.auth_source }",
                    &mut workspace,
                ).await?;
                let identity = identity.peek_facet().unwrap().get::<String>()?;
                assert_eq!(identity, &format!("{} {} {}", account.account_id, account.tenant_id, account.auth_source));

                let conflicting_owners = programs[9].replace("@$0.account", "@$0.account --account duplicate");
                let error = run(&conflicting_owners, &mut workspace).await.unwrap_err();
                let diagnostic = format!("{error:#}");
                assert!(diagnostic.contains("splat supplies --account more than once"), "{diagnostic}");

                let user = |id: &str, label: &str| eyre::Ok(Arc::new(EntraDirectoryObjectUser {
                    id: id.parse()?,
                    display_name: Some(label.to_owned()),
                    mail: Some(format!("{label}@example.invalid")),
                    user_principal_name: None,
                }));
                let expected = user("10000000-0000-4000-8000-000000000001", "expected")?;
                let actual = user("20000000-0000-4000-8000-000000000002", "actual")?;
                // Use typed fixture responses in place of the Microsoft Graph reads.
                let resolution = |address: &str, matches| {
                    eyre::Ok(EntraUserAddressResolution::from_matches(address.parse()?, matches))
                };
                workspace.set("member-resolutions", CliOutput::facet(vec![
                    resolution("expected@example.invalid", vec![Arc::clone(&expected)])?,
                    resolution("unresolved@example.invalid", vec![])?,
                ]))?;
                workspace.set("owner-resolutions", CliOutput::facet(vec![
                    resolution("actual@example.invalid", vec![Arc::clone(&actual)])?,
                    resolution("ambiguous@example.invalid", vec![Arc::clone(&expected), Arc::clone(&actual)])?,
                ]))?;
                for (program, (address, status)) in programs[4..6].iter().zip([
                    ("unresolved@example.invalid", EntraUserAddressResolutionStatus::Unresolved),
                    ("ambiguous@example.invalid", EntraUserAddressResolutionStatus::Ambiguous),
                ]) {
                    let output = run(program, &mut workspace).await?;
                    let report = output.peek_facet().unwrap();
                    let report = facet_json::peek_to_string(report)?;
                    let rows: Vec<EntraUserAddressResolution> = facet_json::from_str(&report)?;
                    assert_eq!(rows.len(), 1);
                    assert_eq!(rows[0].address.as_str(), address);
                    assert_eq!(rows[0].status(), status);
                }
                for program in &programs[6..8] {
                    run(program, &mut workspace).await?;
                }

                workspace.set("direct-members", CliOutput::facet(vec![actual]))?;
                workspace.set("direct-owners", CliOutput::facet(vec![expected]))?;
                run("var show checked-groups | map { $0.groups | map { var show direct-members } } | var set actual-members", &mut workspace).await?;
                run("var show checked-groups | map { $0.groups | map { var show direct-owners } } | var set actual-owners", &mut workspace).await?;
                for (program, label) in programs[10..14].iter().zip(["expected", "actual", "actual", "expected"]) {
                    let output = run(program, &mut workspace).await?;
                    let entries = output.peek_facet().unwrap().get::<Vec<ShellMappedEntry>>()?;
                    let [entry] = entries.as_slice() else {
                        eyre::bail!("expected a result for the selected group");
                    };
                    assert_eq!(entry.key.as_object().unwrap().get("displayName").unwrap().as_string().unwrap().as_str(), "Selected group");
                    let users = entry.value.as_array().unwrap();
                    assert_eq!(users.len(), 1);
                    let user = users.get(0).unwrap().as_object().unwrap();
                    assert_eq!(user.get("displayName").unwrap().as_string().unwrap().as_str(), label);
                    assert_eq!(user.get("mail").unwrap().as_string().unwrap().as_str(), format!("{label}@example.invalid"));
                }
                // Evaluate the notebook's URL conversion before the device-local organization lookup.
                let (source, _) = programs[14]
                    .split_once("\n| select {")
                    .unwrap();
                let organization = run(&format!("{source} | select {{ $_.org_id }} | from string as AzureDevOpsOrganizationUrl"), &mut workspace).await?;
                let organization = organization.peek_facet().unwrap().innermost_peek()
                    .get::<AzureDevOpsOrganizationUrl>()?.clone();
                assert_eq!(organization, "example".parse()?);
                workspace.set("work-item-organization", CliOutput::facet(TrackedAzureDevOpsOrganization {
                    url: organization,
                    tenant_id: Some(account.tenant_id),
                }))?;
                // A work item from the same tenant does not trigger another directory lookup.
                for program in &programs[15..17] {
                    let output = run(program, &mut workspace).await?;
                    let json = facet_json::peek_to_string(output.peek_facet().unwrap())?;
                    assert!(facet_json::from_str::<Vec<EntraUserAddressResolution>>(&json)?.is_empty());
                }
                Ok(())
            })
            .await
    }

    #[tokio::test]
    async fn numbered_map_bindings_follow_nested_inputs_and_items() -> Result<()> {
        use std::collections::BTreeMap;

        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                );
                let run = async |source: &str| {
                    let output = source.parse::<CloudTerrastodonShellExpression>()?
                        .prepare_read_only(&executor, None)
                        .await?
                        .invoke(&executor)
                        .await?;
                    eyre::Ok(output.render(None, true, executor.cancellation())?.unwrap())
                };
                let json = run("[[10,20],[30,40]] | select { $1 | select { whole = $0.1.1, outer = $1.1, input = $2.0, item = $3, current = $_, original = $1.0 } } | as json").await?;
                let rows: Vec<Vec<BTreeMap<String, u32>>> = facet_json::from_str(&json)?;
                assert_eq!(rows.len(), 2);
                for (rows, [first, second]) in rows.into_iter().zip([[10, 20], [30, 40]]) {
                    let expected = [first, second].map(|item| BTreeMap::from([
                        ("whole".to_owned(), 40),
                        ("outer".to_owned(), second),
                        ("input".to_owned(), first),
                        ("item".to_owned(), item),
                        ("current".to_owned(), item),
                        ("original".to_owned(), first),
                    ]));
                    assert_eq!(rows, expected);
                }
                let json = run("[[[2,3],[5,7]]] | select { $1 | select { $3 | select { $0.0.1.1 + $5 } } } | as json").await?;
                assert_eq!(
                    facet_json::from_str::<Vec<Vec<Vec<u32>>>>(&json)?,
                    [[[9, 10], [12, 14]]],
                );
                let parallel = run("[[10,20],[30,40]] | select { $1 | select --throttle-limit 2 { $_ | as json } } | as json").await?;
                let serial = run("[[10,20],[30,40]] | select --no-parallel { $1 | select --no-parallel { $_ | as json } } | as json").await?;
                assert_eq!(parallel, serial);
                assert_eq!(facet_json::from_str::<Vec<Vec<u32>>>(&parallel)?, [[10, 20], [30, 40]]);
                let error = run("[1] | map { $2 }").await.err().unwrap();
                assert!(format!("{error:#}").contains("row binding $2 is unavailable"));
                Ok(())
            })
            .await
    }

    #[tokio::test]
    async fn storing_variables_preserves_cells_and_pending_assignments() -> Result<()> {
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                );
                let tracker = AppWorkTracker::new();
                let ctx = Context::default();
                let mut workspace = NotebookWorkspace::default();
                assert_eq!(workspace.cells.len(), 1);
                assert!(!workspace.cells[0].markdown);
                assert!(workspace.cells[0].source.is_empty());

                let mut assignment = NotebookCell::new(
                    3,
                    false,
                    "$x = [[1],[2],[3]]".to_owned(),
                    NotebookCellTrust::Trusted,
                );
                assert!(assignment.review(&workspace.variables)?);
                assignment.start(
                    &ctx,
                    &workspace.variables,
                    &executor,
                    &GuiWorkCache::CallerOwned,
                    &tracker,
                )?;
                let later = workspace.variables.store(CliOutput::facet(9_u32));

                let completed = tokio::time::timeout(Duration::from_secs(10), async {
                    for cell in workspace.cells.iter_mut().chain([&mut assignment]) {
                        while cell.pending.is_some() {
                            tokio::task::yield_now().await;
                            cell.poll_run(&mut workspace.variables);
                        }
                    }
                })
                .await;
                tracker.finish(executor.cancellation()).await?;
                completed?;

                assert_eq!(workspace.cells.len(), 1);
                assert!(workspace.cells[0].source.is_empty());
                assert!(workspace.variables.get(&later).is_some());
                let matches = "$x | flatten | is [1,2,3]"
                    .parse::<CloudTerrastodonShellExpression>()?
                    .prepare_notebook(&executor)
                    .await?
                    .invoke_with_variables_mut(&executor, &mut workspace.variables)
                    .await?;
                assert!(*matches.peek_facet().unwrap().get::<bool>()?);
                Ok(())
            })
            .await
    }

    #[test]
    fn run_shortcuts_are_consumed_once_by_the_focused_notebook_pane() {
        let context = Context::default();
        let mut cell = NotebookCell::new(
            1,
            false,
            "echo hello".to_string(),
            NotebookCellTrust::Trusted,
        );
        let mut frame = |events, request_focus| {
            let mut shortcuts = [(false, false); 2];
            let mut output = context.run_ui(
                RawInput {
                    events,
                    ..Default::default()
                },
                |ui| {
                    for (pane, shortcut) in shortcuts.iter_mut().enumerate() {
                        ui.push_id(("notebook-pane", pane), |ui| {
                            let editor = ui.make_persistent_id("shell-cell-editor");
                            if request_focus == Some(pane) {
                                ui.memory_mut(|memory| memory.request_focus(editor));
                            }
                            *shortcut = NotebookCell::take_shortcuts(ui, editor);
                            cell.show_source(ui, editor);
                        });
                    }
                },
            );
            output.textures_delta.clear();
            shortcuts
        };
        let enter = |modifiers, pressed| Event::Key {
            key: Key::Enter,
            physical_key: Some(Key::Enter),
            pressed,
            repeat: false,
            modifiers,
        };
        let ctrl = Modifiers::CTRL | Modifiers::COMMAND;
        let shift = Modifiers::SHIFT;
        let neither = [(false, false); 2];
        assert_eq!(frame(vec![], Some(1)), neither);
        assert_eq!(
            frame(
                vec![enter(Modifiers::NONE, true), enter(Modifiers::NONE, false)],
                None
            ),
            neither
        );
        assert_eq!(
            frame(vec![enter(ctrl, true), enter(ctrl, false)], None),
            [(false, false), (true, false)]
        );
        assert_eq!(
            frame(vec![enter(shift, true)], None),
            [(false, false), (true, true)]
        );
        assert_eq!(
            frame(vec![enter(shift, true), enter(shift, false)], Some(0)),
            neither
        );
        assert_eq!(
            frame(
                vec![enter(ctrl | shift, true), enter(ctrl | shift, false)],
                None
            ),
            neither
        );
        assert_eq!(cell.source, "echo hello\n");
    }

    #[tokio::test]
    async fn automatic_ask_returns_to_idle_and_manual_run_offers_review() -> Result<()> {
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                );
                let tracker = AppWorkTracker::new();
                let ctx = Context::default();
                let mut variables = ShellVariables::default();
                let mut cell = NotebookCell::new(
                    1,
                    false,
                    "echo sample".to_owned(),
                    NotebookCellTrust::Trusted,
                );
                let profile = CommandProfile::default();
                let log = OperationAuthorizationDecisionLog::in_memory();
                let now = Instant::now();
                cell.auto_run_due = Some(now);
                cell.run_automatic_if_due(
                    now,
                    &ctx,
                    &variables,
                    &executor,
                    &GuiWorkCache::CallerOwned,
                    &tracker,
                    "book",
                    &profile,
                    &log,
                );
                tokio::time::timeout(Duration::from_secs(10), async {
                    while cell.pending.is_some() {
                        tokio::task::yield_now().await;
                        cell.poll_run(&mut variables);
                    }
                })
                .await?;
                assert!(cell.auto_needs_review);
                assert!(!cell.has_task() && !cell.needs_response() && !cell.has_result());
                assert!(!cell.authorize_and_start(
                    &ctx,
                    &variables,
                    &executor,
                    &GuiWorkCache::CallerOwned,
                    &tracker,
                    "book",
                    &profile,
                    &log,
                    false
                )?);
                assert!(!cell.auto_needs_review);
                let (review, _, _, _) = cell.checking.take().unwrap().recv()??;
                assert_eq!(review.stages.len(), 1);
                assert_eq!(review.stages[0].0.origin, ExecutionOrigin::User);
                tracker.finish(executor.cancellation()).await
            })
            .await
    }

    #[tokio::test]
    async fn auto_evaluation_runs_the_latest_read_only_edit() -> Result<()> {
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                );
                let tracker = AppWorkTracker::new();
                let ctx = Context::default();
                let mut variables = ShellVariables::default();
                let mut cell = NotebookCell::new(
                    1,
                    false,
                    "echo original".to_owned(),
                    NotebookCellTrust::Trusted,
                );
                let human = test_read_profile()?;
                let log = OperationAuthorizationDecisionLog::in_memory();
                let check = |cell: &mut NotebookCell, when, vars: &ShellVariables| {
                    cell.run_automatic_if_due(
                        when,
                        &ctx,
                        vars,
                        &executor,
                        &GuiWorkCache::CallerOwned,
                        &tracker,
                        "automatic-test",
                        &human,
                        &log,
                    );
                };
                let start = Instant::now();
                let delay = NotebookCell::AUTO_EVALUATE_DELAY;
                cell.schedule_automatic_run(&ctx, start);
                check(&mut cell, start, &variables);
                assert!(cell.pending.is_none());
                check(&mut cell, start + delay, &variables);
                assert!(cell.is_automatic());

                let old = cell.pending.as_ref().unwrap().cancellation.clone();
                cell.stop_automatic_run("test edit");
                assert!(old.is_cancelled());
                cell.source = "echo latest".to_owned();
                cell.schedule_automatic_run(&ctx, start + delay);
                check(&mut cell, start + 2 * delay, &variables);
                let completed = tokio::time::timeout(Duration::from_secs(10), async {
                    while cell.pending.is_some() {
                        tokio::task::yield_now().await;
                        cell.poll_run(&mut variables);
                    }
                })
                .await;
                if let Err(error) = completed {
                    tracker.finish(executor.cancellation()).await?;
                    return Err(error.into());
                }
                let output = cell.output.as_ref().unwrap().value.peek_facet().unwrap();
                assert_eq!(output.as_str(), Some("latest"));

                let notebook = NotebookId::new();
                cell.sync_result(notebook, &variables);
                let show = NotebookCellOutputShowArgs {
                    pid: None,
                    notebook: Some(notebook),
                    cell: cell.cell_uuid,
                };
                let inspect = format!("{} | try", show.command())
                    .parse::<CloudTerrastodonShellExpression>()?
                    .prepare_notebook_with_variables(&executor, Some(&variables), true)
                    .await?
                    .invoke_with_variables(&executor, &variables)
                    .await?;
                assert_eq!(
                    inspect.peek_facet().unwrap().innermost_peek().as_str(),
                    Some("latest")
                );
                cell.clear_result();
                cell.sync_result(notebook, &variables);
                assert!(
                    variables
                        .notebook_outputs
                        .get(notebook, cell.cell_uuid, None, None)
                        .is_none()
                );
                cell.source = "run-as agent { echo hi }".into();
                cell.auto_evaluate = false;
                cell.schedule_automatic_run(&ctx, start);
                assert!(cell.auto_run_due.is_none());
                cell.auto_evaluate = true;
                cell.schedule_automatic_run(&ctx, start);
                assert!(cell.auto_run_due.is_some());

                cell.source = "$x = 42".to_owned();
                cell.schedule_automatic_run(&ctx, start);
                check(&mut cell, start + delay, &variables);
                assert!(cell.pending.is_none() && cell.error.is_none());
                assert!(variables.get("x").is_none());
                cell.source = "if { value true } { run-as agent { var unset x } }".to_owned();
                cell.schedule_automatic_run(&ctx, start);
                check(&mut cell, start + delay, &variables);
                assert!(cell.pending.is_none() && cell.error.is_none());
                cell.source = "echo pasted".to_owned();
                cell.trust = NotebookCellTrust::UntrustedClipboard;
                cell.schedule_automatic_run(&ctx, start);
                assert!(cell.auto_run_due.is_none());
                tracker.finish(executor.cancellation()).await?;
                Ok(())
            })
            .await
    }

    #[test]
    fn viewport_culling_skips_offscreen_cells_and_preserves_notebook_scroll_height() -> Result<()> {
        use crate::notebook_ui::GROUP_ACCESS_REVIEW_NOTEBOOK;
        use cloud_terrastodon_app::OutputFormat;
        use cloud_terrastodon_app::OutputPresentation;
        use eframe::egui::Pos2;
        use eframe::egui::Rect;
        use eframe::egui::ScrollArea;

        CancellationToken::new().with_scope(|scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope.clone(),
            );
            let tracker = AppWorkTracker::new();
            let mut workspace = NotebookWorkspace::default();
            workspace.cells.clear();
            let cells: Vec<ShellNotebookCell> = facet_json::from_str(GROUP_ACCESS_REVIEW_NOTEBOOK)?;
            workspace.append_notebook(cells);
            workspace.trust_all_cells();

            let large_json = CliOutput::facet(
                (0..250)
                    .map(|index| format!("unresolved-user-{index}@example.invalid"))
                    .collect::<Vec<_>>(),
            )
            .with_presentation(OutputPresentation::Terminal(OutputFormat::Json));
            let tree_list: Vec<Vec<String>> = (0..220)
                .map(|index| vec![format!("User {index}"), "Matched".to_owned()])
                .collect();
            let tree_output = CliOutput::facet(tree_list);

            for (index, cell) in workspace.cells.iter_mut().enumerate() {
                if !cell.markdown {
                    let output = if index % 2 == 0 {
                        large_json.clone_value()
                    } else {
                        tree_output.clone_value()
                    };
                    cell.output = Some(NotebookCellOutput::new(output, &scope)?);
                }
            }

            let context = Context::default();
            context.global_style_mut(|style| style.animation_time = 0.0);
            let human_profile = test_read_profile()?;
            let notebook_id = workspace.id.to_string();
            let decision_log = OperationAuthorizationDecisionLog::in_memory();
            let total_cells = workspace.cells.len();
            let mut render = || {
                let mut culled_count = 0usize;
                let mut rendered_count = 0usize;
                let mut content_height = 0.0f32;
                let mut frame = context.run_ui(
                    RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1024.0, 700.0))),
                        ..Default::default()
                    },
                    |ui| {
                        let output = ScrollArea::vertical()
                            .id_salt("shell-cells-cull-test")
                            .auto_shrink([false, false])
                            .show_viewport(ui, |ui, viewport| {
                                ui.spacing_mut().item_spacing.y = 0.0;
                                let content_origin_y = ui.min_rect().top();
                                let available_width = ui.available_width();
                                let visible_top = viewport.min.y - 240.0;
                                let visible_bottom = viewport.max.y + 240.0;
                                for (index, cell) in workspace.cells.iter_mut().enumerate() {
                                    ui.push_id(cell.id, |ui| {
                                        let cell_top =
                                            ui.next_widget_position().y - content_origin_y;
                                        let editor_id = ui.make_persistent_id("shell-cell-editor");
                                        let has_focus =
                                            ui.memory(|memory| memory.has_focus(editor_id));
                                        if let Some(height) =
                                            cell.culled_height(available_width, false, has_focus)
                                            && (cell_top + height < visible_top
                                                || cell_top > visible_bottom)
                                        {
                                            culled_count += 1;
                                            ui.allocate_space(vec2(available_width, height));
                                        } else {
                                            rendered_count += 1;
                                            cell.show(
                                                ui,
                                                &mut workspace.variables,
                                                &executor,
                                                &GuiWorkCache::CallerOwned,
                                                &tracker,
                                                &notebook_id,
                                                &human_profile,
                                                &decision_log,
                                                false,
                                                false,
                                                index,
                                                false,
                                                false,
                                                false,
                                                |_, _| {},
                                            );
                                        }
                                    });
                                }
                            });
                        content_height = output.content_size.y;
                    },
                );
                frame.textures_delta.clear();
                let last_gutter_label = format!("[{total_cells}]");
                let drew_last_cell_gutter = frame.shapes.iter().any(|clipped| {
                    matches!(&clipped.shape, Shape::Text(text) if text.galley.text() == last_gutter_label)
                });
                (
                    frame.shapes.len(),
                    culled_count,
                    rendered_count,
                    content_height,
                    drew_last_cell_gutter,
                )
            };

            let (
                first_shapes,
                first_culled,
                first_rendered,
                first_height,
                first_drew_last_gutter,
            ) = render();
            let (
                second_shapes,
                second_culled,
                second_rendered,
                second_height,
                second_drew_last_gutter,
            ) = render();
            assert_eq!(first_culled, 0);
            assert_eq!(first_rendered, total_cells);
            assert!(
                first_drew_last_gutter,
                "first measurement frame should draw all cells including off-screen cell [{total_cells}]"
            );
            assert!(
                second_culled >= 20,
                "expected majority of {total_cells} populated cells to be culled off-screen, got {second_culled}"
            );
            assert!(
                second_rendered * 5 < first_rendered,
                "expected off-screen culling to skip >80% of cells: first={first_rendered}, second={second_rendered}"
            );
            assert!(
                !second_drew_last_gutter,
                "culled off-screen cell [{total_cells}] should not emit gutter shapes on the second frame"
            );
            assert!(
                first_shapes.saturating_sub(second_shapes) >= 100,
                "expected off-screen culling to eliminate off-screen cell shapes: first={first_shapes}, second={second_shapes}"
            );
            assert!(
                (first_height - second_height).abs() < 1.0,
                "scroll height must stay stable across culling: first={first_height}, second={second_height}"
            );
            Ok(())
        })
    }

    #[tokio::test]
    async fn human_typed_write_prompts_via_unified_permissions_and_keeps_agent_grants_separate()
    -> Result<()> {
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope.clone(),
                );
                let tracker = AppWorkTracker::default();
                let variables = ShellVariables::default();
                let decision_log = OperationAuthorizationDecisionLog::in_memory();
                let human_profile = CommandProfile::default();
                let notebook_id = "nb-auth-test";

                let mut cell = NotebookCell::new(
                    1,
                    false,
                    "agent prompt set \"hello from notebook\"".to_owned(),
                    NotebookCellTrust::Trusted,
                );

                // Auto-evaluation never executes writes and never opens an approval prompt.
                let now = Instant::now();
                cell.auto_run_due = Some(now);
                cell.run_automatic_if_due(
                    now,
                    &Context::default(),
                    &variables,
                    &executor,
                    &GuiWorkCache::CallerOwned,
                    &tracker,
                    notebook_id,
                    &human_profile,
                    &decision_log,
                );
                assert!(cell.pending.is_none());
                assert!(cell.pending_approval.is_none());

                // Manual run on a write command opens the unified inline Notebook approval prompt.
                let advanced = cell.authorize_and_start(
                    &Context::default(),
                    &variables,
                    &executor,
                    &GuiWorkCache::CallerOwned,
                    &tracker,
                    notebook_id,
                    &human_profile,
                    &decision_log,
                    true,
                )?;
                assert!(!advanced);
                assert!(cell.pending.is_none());
                let (checked, _, _, _) = cell.checking.take().unwrap().recv()??;
                cell.pending_approval = Some(checked);
                let approval = cell
                    .pending_approval
                    .as_mut()
                    .expect("human-typed write must require inline approval by default");
                assert_eq!(approval.stages.len(), 1);
                assert!(!approval.also_grant_agent);

                // Grant at ThisNotebook [Human] without checking also_grant_agent.
                assert_eq!(
                    approval.stages[0].2.as_ref().unwrap().permit.max_uses,
                    Some(1)
                );
                assert!(approval.scope_context.cell_run_id.is_some());
                let permit = &mut approval.stages[0].2.as_mut().unwrap().permit;
                permit.scope = cloud_terrastodon_execution::OperationAuthorizationScope::Notebook {
                    notebook_id: notebook_id.into(),
                    origin: ExecutionOrigin::User,
                };
                permit.max_uses = Some(3);
                approval.submit(&decision_log)?;

                // Human request in this notebook is now permitted. Agent request still asks.
                let human_req = approval.stages[0].0.clone();
                let mut agent_req = human_req.clone();
                agent_req.caller = Some(ShellRunAs::Agent.caller(&human_req.effective_caller()));
                agent_req.origin = ExecutionOrigin::Agent;
                let now_ts = Timestamp::now();
                assert!(matches!(
                    human_profile
                        .evaluate_at(&human_req, &[], Some(&decision_log), false, now_ts, &scope)
                        .await?,
                    OperationAuthorizationDecision::Permit(_)
                ));
                assert!(matches!(
                    CommandProfile::default()
                        .evaluate_at(&agent_req, &[], Some(&decision_log), false, now_ts, &scope)
                        .await?,
                    OperationAuthorizationDecision::Ask(_)
                ));
                for _ in 0..3 {
                    assert!(matches!(
                        decision_log.evaluate_at(&human_req, now_ts)?,
                        OperationAuthorizationDecision::Permit(_)
                    ));
                }
                assert!(!matches!(
                    decision_log.evaluate_at(&human_req, now_ts)?,
                    OperationAuthorizationDecision::Permit(_)
                ));
                eyre::Ok(())
            })
            .await
    }

    #[tokio::test]
    async fn play_button_retries_cell_while_awaiting_approval() -> Result<()> {
        use eframe::egui::PointerButton;
        use eframe::egui::Pos2;
        use eframe::egui::Rect;
        use eframe::egui::Shape;

        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope.clone(),
                );
                let tracker = AppWorkTracker::new();
                let mut variables = ShellVariables::default();
                let decision_log = OperationAuthorizationDecisionLog::in_memory();
                let human_profile = CommandProfile::default();
                let notebook_id = "nb-retry-test";

                let mut cell = NotebookCell::new(
                    1,
                    false,
                    "agent prompt set \"hello from retry\"".to_owned(),
                    NotebookCellTrust::Trusted,
                );

                // First manual run pauses on approval.
                assert!(!cell.authorize_and_start(
                    &Context::default(),
                    &variables,
                    &executor,
                    &GuiWorkCache::CallerOwned,
                    &tracker,
                    notebook_id,
                    &human_profile,
                    &decision_log,
                    false,
                )?);
                let (checked, _, _, _) = cell.checking.take().unwrap().recv()??;
                cell.pending_approval = Some(checked);
                assert!(cell.can_retry_approval());
                assert!(cell.needs_response());

                // First render locates the gutter Play button and verifies shell syntax highlighting.
                let ctx = Context::default();
                let render_cell = |cell: &mut NotebookCell,
                                   variables: &mut ShellVariables,
                                   events: Vec<Event>| {
                    let mut output = ctx.run_ui(
                        RawInput {
                            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(900.0, 600.0))),
                            events,
                            ..Default::default()
                        },
                        |ui| {
                            cell.show(
                                ui,
                                variables,
                                &executor,
                                &GuiWorkCache::CallerOwned,
                                &tracker,
                                notebook_id,
                                &human_profile,
                                &decision_log,
                                false,
                                false,
                                0,
                                false,
                                false,
                                false,
                                |_, _| {},
                            );
                        },
                    );
                    output.textures_delta.clear();
                    output.shapes
                };

                let shapes = render_cell(&mut cell, &mut variables, vec![]);
                let play_candidates: Vec<_> = shapes
                    .iter()
                    .filter_map(|shape| match &shape.shape {
                        Shape::Text(text) if text.galley.text() == "▶" => {
                            Some((text.pos, text.visual_bounding_rect(), shape.clip_rect))
                        }
                        _ => None,
                    })
                    .collect();
                let play_pos = play_candidates
                    .first()
                    .map(|(_, rect, _)| rect.center())
                    .expect("expected enabled Play icon while awaiting approval");
                let highlighted_source = shapes.iter().any(|shape| {
                    matches!(
                        &shape.shape,
                        Shape::Text(text)
                            if text.galley.text().contains("agent prompt set")
                                && text.galley.job.sections.len() > 1
                    )
                });
                assert!(
                    highlighted_source,
                    "code cell editor should render syntax-highlighted shell tokens"
                );

                // Clicking Play cancels pending_approval and starts a fresh authorization check.
                render_cell(
                    &mut cell,
                    &mut variables,
                    vec![Event::PointerMoved(play_pos)],
                );
                render_cell(
                    &mut cell,
                    &mut variables,
                    vec![
                        Event::PointerMoved(play_pos),
                        Event::PointerButton {
                            pos: play_pos,
                            button: PointerButton::Primary,
                            pressed: true,
                            modifiers: Modifiers::NONE,
                        },
                    ],
                );
                render_cell(
                    &mut cell,
                    &mut variables,
                    vec![
                        Event::PointerMoved(play_pos),
                        Event::PointerButton {
                            pos: play_pos,
                            button: PointerButton::Primary,
                            pressed: false,
                            modifiers: Modifiers::NONE,
                        },
                    ],
                );
                assert!(
                    cell.pending_approval.is_none(),
                    "Play click while awaiting approval should clear pending approval (play_candidates={play_candidates:?}, can_retry={}, error={:?})",
                    cell.can_retry_approval(),
                    cell.error.as_ref().map(|e| e.to_string()),
                );
                assert!(
                    cell.checking.is_some(),
                    "Play click while awaiting approval should restart cell authorization"
                );
                let (rechecked, _, _, _) = cell.checking.take().unwrap().recv()??;
                assert_eq!(rechecked.stages.len(), 1);
                tracker.finish(executor.cancellation()).await?;
                eyre::Ok(())
            })
            .await
    }

    #[tokio::test]
    async fn notebook_cell_pick_command_suspends_and_resumes_with_selected_model() -> Result<()> {
        use cloud_terrastodon_ollama_types::OllamaModel;
        use cloud_terrastodon_ollama_types::OllamaModelName;

        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope.clone(),
                );
                let tracker = AppWorkTracker::new();
                let ctx = Context::default();
                let mut variables = ShellVariables::default();
                let make_model = |name: &str, size: u64| -> Result<OllamaModel> {
                    let model_name: OllamaModelName = name.parse()?;
                    Ok(OllamaModel {
                        name: model_name.clone(),
                        model: model_name,
                        modified_at: Timestamp::UNIX_EPOCH,
                        size,
                        digest: format!("sha256:{name}"),
                        details: None,
                        capabilities: Vec::new(),
                        remote_model: None,
                        remote_host: None,
                    })
                };
                variables.set(
                    "models",
                    CliOutput::facet(vec![
                        make_model("llama3.2:latest", 2_000_000_000)?,
                        make_model("qwen2.5:7b", 4_700_000_000)?,
                    ]),
                )?;

                let mut cell = NotebookCell::new(
                    1,
                    false,
                    "$model = $models | pick \"Choose an Ollama model\" | select name".to_owned(),
                    NotebookCellTrust::Trusted,
                );
                cell.start(
                    &ctx,
                    &variables,
                    &executor,
                    &GuiWorkCache::CallerOwned,
                    &tracker,
                )?;

                tokio::time::timeout(Duration::from_secs(10), async {
                    while cell.picker.is_none() && cell.has_task() {
                        cell.poll_run(&mut variables);
                        tokio::task::yield_now().await;
                    }
                })
                .await?;
                assert!(
                    cell.picker.is_some(),
                    "expected inline picker: {:?}",
                    cell.error
                );
                assert!(cell.needs_response());

                let submitted = cell.picker.as_mut().unwrap().submit_index(1)?;
                assert!(submitted);

                tokio::time::timeout(Duration::from_secs(10), async {
                    while cell.has_task() {
                        cell.poll_run(&mut variables);
                        tokio::task::yield_now().await;
                    }
                })
                .await?;
                assert!(cell.error.is_none(), "{:?}", cell.error);
                let chosen = variables
                    .get("model")
                    .expect("model variable should be bound")
                    .peek_facet()
                    .unwrap()
                    .innermost_peek()
                    .get::<OllamaModelName>()?;
                assert_eq!(chosen.as_str(), "qwen2.5:7b");
                tracker.finish(executor.cancellation()).await?;
                eyre::Ok(())
            })
            .await
    }

    #[tokio::test]
    async fn per_cell_permissions_tracks_flattened_map_stages_human_grants_and_denials()
    -> Result<()> {
        use notebook_cell_permission_outcome::NotebookCellPermissionOutcome;

        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope.clone(),
                );
                let tracker = AppWorkTracker::new();
                let ctx = Context::default();
                let variables = ShellVariables::default();
                let decision_log = OperationAuthorizationDecisionLog::in_memory();
                let read_profile = test_read_profile()?;
                let notebook_id = "nb-permissions-trace";

                // 1. Flattened pipeline with nested `map { echo $_ }` records outer and inner stages.
                let mut mapped_cell = NotebookCell::new(
                    1,
                    false,
                    "[\"a\", \"b\"] | map { echo $_ }".to_owned(),
                    NotebookCellTrust::Trusted,
                );
                mapped_cell.authorize_and_start(
                    &ctx,
                    &variables,
                    &executor,
                    &GuiWorkCache::CallerOwned,
                    &tracker,
                    notebook_id,
                    &read_profile,
                    &decision_log,
                    false,
                )?;
                let (checked, _, _, _) = mapped_cell.checking.take().unwrap().recv()??;
                assert!(checked.denied.is_none());
                assert!(checked.stages.is_empty());
                assert!(
                    checked
                        .permissions
                        .stages
                        .iter()
                        .any(|stage| stage.command == "map"),
                    "expected outer map stage in {:?}",
                    checked.permissions.stages
                );
                let inner_echo = checked
                    .permissions
                    .stages
                    .iter()
                    .find(|stage| stage.command == "echo")
                    .expect("expected flattened inner echo stage from map block");
                assert_eq!(
                    inner_echo.operation,
                    "cloud_terrastodon_shell::echo_command::EchoCommand"
                );
                assert_eq!(inner_echo.outcome, NotebookCellPermissionOutcome::Permit);
                assert!(
                    inner_echo.reason.contains("reads"),
                    "expected matched profile rule id in reason: {}",
                    inner_echo.reason
                );

                // 2. Write command asks first, then reports human approval granted after submission.
                let strict_profile = CommandProfile::default();
                let mut write_cell = NotebookCell::new(
                    2,
                    false,
                    "agent prompt set \"hello\"".to_owned(),
                    NotebookCellTrust::Trusted,
                );
                write_cell.authorize_and_start(
                    &ctx,
                    &variables,
                    &executor,
                    &GuiWorkCache::CallerOwned,
                    &tracker,
                    notebook_id,
                    &strict_profile,
                    &decision_log,
                    false,
                )?;
                let (checked_write, _, _, _) = write_cell.checking.take().unwrap().recv()??;
                assert_eq!(checked_write.permissions.stages.len(), 1);
                let stage = &checked_write.permissions.stages[0];
                assert_eq!(stage.command, "agent prompt set");
                assert_eq!(stage.effects_label(), "Write");
                assert_eq!(stage.outcome, NotebookCellPermissionOutcome::Ask);

                checked_write.submit(&decision_log)?;
                write_cell.authorize_in_run(
                    &ctx,
                    &variables,
                    &executor,
                    checked_write.scope_context,
                    &strict_profile,
                    &decision_log,
                    false,
                )?;
                let (after_grant, _, _, _) = write_cell.checking.take().unwrap().recv()??;
                let granted_stage = &after_grant.permissions.stages[0];
                assert_eq!(granted_stage.outcome, NotebookCellPermissionOutcome::Permit);
                assert!(
                    granted_stage.reason.contains("Human approval granted"),
                    "expected human grant explanation, got: {}",
                    granted_stage.reason
                );

                // 3. Denied rule still populates cell permissions with the exact denial reason.
                let deny_profile = CommandProfile {
                    rules: vec![cloud_terrastodon_shell::ShellRuleEntry {
                        revision: None,
                        id: "deny-all".parse()?,
                        expression: "deny --reason \"blocked in test\"".parse()?,
                    }],
                    ..Default::default()
                };
                let mut denied_cell = NotebookCell::new(
                    3,
                    false,
                    "echo blocked".to_owned(),
                    NotebookCellTrust::Trusted,
                );
                denied_cell.authorize_and_start(
                    &ctx,
                    &variables,
                    &executor,
                    &GuiWorkCache::CallerOwned,
                    &tracker,
                    notebook_id,
                    &deny_profile,
                    &decision_log,
                    false,
                )?;
                let (checked_denied, _, _, _) = denied_cell.checking.take().unwrap().recv()??;
                assert!(checked_denied.denied.is_some());
                let denied_stage = &checked_denied.permissions.stages[0];
                assert_eq!(denied_stage.outcome, NotebookCellPermissionOutcome::Deny);
                assert!(
                    denied_stage.reason.contains("deny-all")
                        && denied_stage.reason.contains("blocked in test"),
                    "expected rule id and denial reason, got: {}",
                    denied_stage.reason
                );

                tracker.finish(executor.cancellation()).await?;
                eyre::Ok(())
            })
            .await
    }

    #[tokio::test]
    async fn play_button_switches_immediately_to_stop_during_preflight_and_cancels() -> Result<()> {
        use eframe::egui::PointerButton;
        use eframe::egui::Pos2;
        use eframe::egui::Rect;
        use eframe::egui::Shape;

        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope.clone(),
                );
                let tracker = AppWorkTracker::new();
                let mut variables = ShellVariables::default();
                let decision_log = OperationAuthorizationDecisionLog::in_memory();
                let human_profile = test_read_profile()?;
                let notebook_id = "nb-play-preflight-test";

                let mut cell = NotebookCell::new(
                    1,
                    false,
                    "echo immediate".to_owned(),
                    NotebookCellTrust::Trusted,
                );

                // Starting preflight immediately marks the cell running and NOT waiting for response.
                let advanced = cell.authorize_and_start(
                    &Context::default(),
                    &variables,
                    &executor,
                    &GuiWorkCache::CallerOwned,
                    &tracker,
                    notebook_id,
                    &human_profile,
                    &decision_log,
                    false,
                )?;
                assert!(!advanced);
                assert!(cell.checking.is_some());
                assert!(cell.is_running());
                assert!(!cell.needs_response());

                // Hold preflight open deterministically so we can inspect the Play/Stop button
                // and status row before preflight completes.
                let preflight_cancel = CancellationToken::new();
                let (_hold_tx, hold_rx) = std::sync::mpsc::channel();
                cell.checking = Some(NotebookCellPreflight::new(
                    hold_rx,
                    Instant::now(),
                    preflight_cancel.clone(),
                ));

                let ctx = Context::default();
                let render_cell = |cell: &mut NotebookCell,
                                   variables: &mut ShellVariables,
                                   events: Vec<Event>| {
                    let mut output = ctx.run_ui(
                        RawInput {
                            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(900.0, 600.0))),
                            events,
                            ..Default::default()
                        },
                        |ui| {
                            cell.show(
                                ui,
                                variables,
                                &executor,
                                &GuiWorkCache::CallerOwned,
                                &tracker,
                                notebook_id,
                                &human_profile,
                                &decision_log,
                                false,
                                false,
                                0,
                                false,
                                false,
                                false,
                                |_, _| {},
                            );
                        },
                    );
                    output.textures_delta.clear();
                    output.shapes
                };

                let shapes = render_cell(&mut cell, &mut variables, vec![]);
                let stop_pos = shapes
                    .iter()
                    .find_map(|shape| match &shape.shape {
                        Shape::Text(text) if text.galley.text() == "■" => {
                            Some(text.visual_bounding_rect().center())
                        }
                        _ => None,
                    })
                    .expect("expected immediate Stop (■) icon while preflight is in progress");
                assert!(
                    !shapes.iter().any(|shape| matches!(
                        &shape.shape,
                        Shape::Text(text) if text.galley.text() == "Waiting for approval"
                    )),
                    "preflight must not misreport 'Waiting for approval'"
                );

                // Clicking ■ cancels preflight cleanly without waiting for it to finish.
                render_cell(
                    &mut cell,
                    &mut variables,
                    vec![Event::PointerMoved(stop_pos)],
                );
                render_cell(
                    &mut cell,
                    &mut variables,
                    vec![
                        Event::PointerMoved(stop_pos),
                        Event::PointerButton {
                            pos: stop_pos,
                            button: PointerButton::Primary,
                            pressed: true,
                            modifiers: Modifiers::NONE,
                        },
                    ],
                );
                render_cell(
                    &mut cell,
                    &mut variables,
                    vec![
                        Event::PointerMoved(stop_pos),
                        Event::PointerButton {
                            pos: stop_pos,
                            button: PointerButton::Primary,
                            pressed: false,
                            modifiers: Modifiers::NONE,
                        },
                    ],
                );
                assert!(preflight_cancel.is_cancelled());
                assert!(cell.checking.is_none());
                assert!(!cell.is_running());

                tracker.finish(executor.cancellation()).await?;
                eyre::Ok(())
            })
            .await
    }

    #[test]
    fn cell_captures_and_displays_logs_after_global_log_buffer_clear_and_rerun() -> Result<()> {
        use eframe::egui::Event;
        use eframe::egui::Modifiers;
        use eframe::egui::PointerButton;
        use eframe::egui::Pos2;
        use eframe::egui::Rect;
        use eframe::egui::Shape;
        use std::path::Path;
        use teamy_tracing::capture::LogBuffer;
        use tracing::Level;

        // `init_tracing` installs CT's real process-global subscriber (with
        // CaptureLayer + DEBUG history filter across preflight OS threads and
        // tokio tasks). Run in an isolated child test process so callsite
        // interest caches cannot race with unrelated parallel unit tests.
        const CHILD: &str = "CT_CELL_LOGS_AFTER_CLEAR_TEST";
        if std::env::var_os(CHILD).is_none() {
            let status = std::process::Command::new(std::env::current_exe()?)
                .args([
                    "--exact",
                    "notebook_cell::tests::cell_captures_and_displays_logs_after_global_log_buffer_clear_and_rerun",
                    "--nocapture",
                ])
                .env(CHILD, "1")
                .status()?;
            assert!(status.success(), "isolated cell-logs test child failed");
            return Ok(());
        }

        let capture = LogBuffer::new();
        cloud_terrastodon_tracing::init_tracing(
            Level::INFO,
            None::<Level>,
            None::<&Path>,
            Some(capture.clone()),
        )?;
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;

        // Emit historical logs and simulate clicking Clear in the Logs page.
        tracing::info!("historical log before clear");
        let mut end = 0;
        assert!(!capture.records_since(&mut end).is_empty());
        capture.acknowledge_through(end);
        assert!(capture.records_since(&mut 0).is_empty());

        runtime.block_on(CancellationToken::new().with_async_scope(async |scope| {
            let executor = CloudTerrastodonExecutor::new(
                WorkCache::temporary()?,
                Arc::new(AnonymousAuthenticationProvider),
                scope.clone(),
            );
            let tracker = AppWorkTracker::new();
            let ctx = Context::default();
            let mut variables = ShellVariables::default();
            let decision_log = OperationAuthorizationDecisionLog::in_memory();
            let human_profile = test_read_profile()?;
            let notebook_id = "nb-logs-after-clear";

            let mut cell = NotebookCell::new(
                1,
                false,
                "echo logged".to_owned(),
                NotebookCellTrust::Trusted,
            );
            // Sync the cell's cursor before running (mirrors poll_notebook_runs).
            cell.poll_logs(&capture, end);
            cell.authorize_and_start(
                &ctx,
                &variables,
                &executor,
                &GuiWorkCache::CallerOwned,
                &tracker,
                notebook_id,
                &human_profile,
                &decision_log,
                false,
            )?;
            let (_approval, source, caller, ready_expression) =
                cell.checking.take().unwrap().recv()??;
            let authorized = executor.clone().with_caller(caller);
            let expression = match ready_expression {
                Some(expression) => expression,
                None => source.parse()?,
            };
            let logs = cell.logs.take();
            cell.start_expression_with(
                expression,
                &ctx,
                &variables,
                &authorized,
                &GuiWorkCache::CallerOwned,
                &tracker,
                NotebookAdmission::Manual(human_profile.clone(), decision_log.clone()),
                Instant::now(),
                logs,
            )?;

            tokio::time::timeout(Duration::from_secs(10), async {
                while cell.is_running() {
                    tokio::task::yield_now().await;
                    cell.poll_run(&mut variables);
                    cell.poll_logs(&capture, end);
                }
            })
            .await?;
            cell.poll_logs(&capture, end);
            assert!(cell.error.is_none(), "{:?}", cell.error);

            // Render NotebookCellLogs: must show "Logs" (not "No logs emitted") and
            // display captured DEBUG lifecycle records immediately when expanded.
            let show_args = NotebookCellOutputShowArgs {
                pid: None,
                notebook: Some(NotebookId::new()),
                cell: cell.cell_uuid,
            };
            let ui_ctx = Context::default();
            ui_ctx.global_style_mut(|style| style.animation_time = 0.0);
            let draw_logs = |cell: &mut NotebookCell, events: Vec<Event>| {
                let mut frame = ui_ctx.run_ui(
                    RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(900.0, 500.0))),
                        events,
                        ..Default::default()
                    },
                    |ui| NotebookCellLogs::show(cell.logs.as_mut(), ui, show_args.clone()),
                );
                frame.textures_delta.clear();
                frame.shapes
            };
            let collapsed = draw_logs(&mut cell, vec![]);
            assert!(
                !collapsed.iter().any(|shape| matches!(
                    &shape.shape,
                    Shape::Text(text) if text.galley.text() == "No logs emitted for this cell"
                )),
                "cell run after clearing logs must not say 'No logs emitted for this cell'; captured={:?}",
                capture.records_since(&mut 0)
            );
            let logs_pos = collapsed
                .iter()
                .find_map(|shape| match &shape.shape {
                    Shape::Text(text) if text.galley.text() == "Logs" => {
                        Some(text.visual_bounding_rect().center())
                    }
                    _ => None,
                })
                .expect("expected expandable Logs header for cell run");
            draw_logs(
                &mut cell,
                vec![
                    Event::PointerMoved(logs_pos),
                    Event::PointerButton {
                        pos: logs_pos,
                        button: PointerButton::Primary,
                        pressed: true,
                        modifiers: Modifiers::NONE,
                    },
                ],
            );
            draw_logs(
                &mut cell,
                vec![
                    Event::PointerMoved(logs_pos),
                    Event::PointerButton {
                        pos: logs_pos,
                        button: PointerButton::Primary,
                        pressed: false,
                        modifiers: Modifiers::NONE,
                    },
                ],
            );
            let expanded = draw_logs(&mut cell, vec![]);
            assert!(
                expanded.iter().any(|shape| matches!(
                    &shape.shape,
                    Shape::Text(text)
                        if text.galley.text().contains("Notebook cell preflight completed")
                            || text.galley.text().contains("Starting notebook cell execution")
                            || text.galley.text().contains("Completed notebook cell execution")
                )),
                "expanding cell Logs must immediately display captured cell lifecycle records"
            );

            tracker.finish(executor.cancellation()).await?;
            eyre::Ok(())
        }))
    }
}
