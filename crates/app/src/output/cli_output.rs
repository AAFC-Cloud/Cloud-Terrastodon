use super::CliOutputValue;
use super::OutputFormat;
use super::OutputPresentation;
use super::facet_cli_output::FacetCliOutput;
use super::facet_output_view::FacetOutputView;
use super::facet_with_text_cli_output::FacetWithTextCliOutput;
use super::output_writer::OutputWriter;
use cloud_terrastodon_execution::DisclosurePolicy;
use cloud_terrastodon_execution::LiveHandle;
use cloud_terrastodon_execution::LiveHandleRef;
use cloud_terrastodon_execution::ProvenanceSource;
use cloud_terrastodon_execution::ResourceDescriptor;
use cloud_terrastodon_execution::ValueProvenance;
use eyre::Context;
use facet::Facet;
use facet_reflect::Peek;
use std::io;
use std::io::IsTerminal;
use std::io::Write;
use std::sync::Arc;
use teamy_cancellation::CancellableWriter;
use teamy_cancellation::CancellationScope;

/// A command's output and optional result to return after emission.
pub struct CliOutput {
    provenance: ValueProvenance,
    live_handle: Option<LiveHandleRef>,
    historical_receipt: Option<ResourceDescriptor>,
    value: Option<Arc<dyn CliOutputValue>>,
    result: eyre::Result<()>,
    presentation: Option<OutputPresentation>,
    max_share_tokens: Option<u64>,
    // Completed work can owe a final report even after cancellation. Keep that
    // responsibility with the output, rather than teaching App about commands.
    required_emission: Option<&'static str>,
}

impl core::fmt::Debug for CliOutput {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("CliOutput")
            .field("has_value", &self.value.is_some())
            .field("has_error", &self.result.is_err())
            .field("max_share_tokens", &self.max_share_tokens)
            .field("required_emission", &self.required_emission)
            .finish()
    }
}

impl CliOutput {
    pub fn provenance(&self) -> &ValueProvenance {
        &self.provenance
    }
    #[must_use]
    pub fn with_provenance(mut self, provenance: ValueProvenance) -> Self {
        self.provenance = self.provenance.join(&provenance);
        self
    }
    #[must_use]
    /// Release only the authorized projection, preserving its source history.
    pub fn declassified(mut self, authority: impl Into<String>) -> Self {
        self.provenance = self.provenance.declassified(authority);
        self
    }
    pub fn with_disclosure(mut self, disclosure: DisclosurePolicy) -> Self {
        self.provenance = self.provenance.with_disclosure(disclosure);
        self
    }
    /// Pair a reflected summary with the owning lease. Receipts retain only metadata.
    pub fn facet_live_handle<T: Facet<'static> + Send + Sync + 'static>(
        value: T,
        handle: Arc<dyn LiveHandle>,
    ) -> Self {
        Self::from_live_handle(
            FacetCliOutput {
                value: Arc::new(value),
                pipeline_rows: |v: &T| v,
            },
            handle,
        )
    }
    pub fn from_live_handle(
        value: impl CliOutputValue + 'static,
        handle: Arc<dyn LiveHandle>,
    ) -> Self {
        let mut output = Self::new(value);
        output.provenance = ValueProvenance::new().with_source(ProvenanceSource::LiveHandle {
            handle_id: handle.handle_id(),
            kind: handle.descriptor().kind,
        });
        output.live_handle = Some(LiveHandleRef::new(handle));
        output
    }
    pub fn live_handle(&self) -> Option<&LiveHandleRef> {
        self.live_handle.as_ref()
    }
    pub fn historical_receipt(&self) -> Option<&ResourceDescriptor> {
        self.historical_receipt.as_ref()
    }
    /// Preserve a producer's resource identity across implicit materialization.
    /// This does not confer ownership or keep the producer alive.
    pub fn with_source_receipt(mut self, source: &Self) -> eyre::Result<Self> {
        eyre::ensure!(
            self.live_handle.is_none() && self.historical_receipt.is_none(),
            "Cannot replace an existing resource identity"
        );
        self.historical_receipt = Some(
            source
                .live_handle
                .as_ref()
                .ok_or_else(|| eyre::eyre!("Expected a live producer"))?
                .descriptor(),
        );
        self.provenance = self.provenance.join(&source.provenance);
        self.retain_receipt();
        Ok(self)
    }
    /// Historical values never retain a live renderer or its lease.
    #[must_use]
    pub fn clone_receipt(&self) -> Self {
        let Some(handle) = &self.live_handle else {
            return self.clone_value();
        };
        let mut receipt = Self::facet(handle.receipt_summary());
        receipt.historical_receipt = Some(handle.descriptor());
        receipt.provenance = self.provenance.clone();
        receipt.retain_receipt();
        receipt.max_share_tokens = self.max_share_tokens;
        receipt.presentation = self.presentation;
        receipt
    }

    /// Borrow a specific renderer, including live handles that have no immutable Facet view.
    pub fn renderer<T: CliOutputValue>(&self) -> Option<&T> {
        let renderer: &dyn std::any::Any = self.value.as_deref()?;
        renderer.downcast_ref()
    }
    /// Construct output with a custom streaming renderer.
    #[must_use]
    pub fn new(value: impl CliOutputValue + 'static) -> Self {
        Self {
            value: Some(Arc::new(value)),
            result: Ok(()),
            presentation: None,
            max_share_tokens: None,
            required_emission: None,
            provenance: ValueProvenance::new(),
            live_handle: None,
            historical_receipt: None,
        }
    }

    /// Return no output, for commands which already perform their own interaction.
    #[must_use]
    pub const fn none() -> Self {
        Self {
            value: None,
            result: Ok(()),
            presentation: None,
            max_share_tokens: None,
            required_emission: None,
            provenance: ValueProvenance::new(),
            live_handle: None,
            historical_receipt: None,
        }
    }

    /// Share the typed value and its renderer for later inspection or use in a pipeline.
    /// The original output retains its command result and required emission obligation.
    /// Emitting the cloned value succeeds unless it encounters a new error.
    #[must_use]
    pub fn clone_value(&self) -> Self {
        Self {
            value: self.value.clone(),
            provenance: self.provenance.clone(),
            live_handle: self.live_handle.clone(),
            historical_receipt: self.historical_receipt.clone(),
            presentation: self.presentation,
            max_share_tokens: self.max_share_tokens,
            ..Self::none()
        }
    }

    /// Prefer a representation when the caller leaves the format on automatic.
    #[must_use]
    pub fn with_default_format(self, format: OutputFormat) -> Self {
        self.with_presentation(OutputPresentation::Terminal(format))
    }

    /// Set a preferred view while retaining the output's typed value and renderer.
    #[must_use]
    pub fn with_presentation(mut self, presentation: OutputPresentation) -> Self {
        self.presentation = Some(presentation);
        self
    }

    pub fn presentation(&self) -> Option<OutputPresentation> {
        self.presentation
    }

    /// Cap the estimated tokens shared for this result with an agent model.
    #[must_use]
    pub fn with_max_share_tokens(mut self, max_tokens: u64) -> Self {
        self.max_share_tokens = Some(max_tokens);
        self
    }

    /// The estimated token ceiling for sharing this result with an agent model.
    pub fn max_share_tokens(&self) -> Option<u64> {
        self.max_share_tokens
    }

    /// Remove any sharing token ceiling so a one-off limit does not stick to saved results.
    #[must_use]
    pub fn without_max_share_tokens(mut self) -> Self {
        self.max_share_tokens = None;
        self
    }

    /// The format preferred for automatic terminal emission.
    pub fn default_format(&self) -> Option<OutputFormat> {
        self.presentation
            .and_then(OutputPresentation::terminal_format)
    }

    /// Whether this command produced a value that can be rendered.
    pub fn has_value(&self) -> bool {
        self.value.is_some()
    }

    fn resolve_format(
        &self,
        requested: Option<OutputFormat>,
        stdout_is_terminal: bool,
    ) -> OutputFormat {
        let format = match requested {
            None | Some(OutputFormat::Auto) => self.default_format(),
            explicit => explicit,
        };
        OutputFormat::resolve(format, stdout_is_terminal)
    }

    /// Use Facet's pretty printer for text/`facet-pretty` and serializer for JSON.
    ///
    /// JSON and pretty output stream through the cancellation-aware writer.
    /// Checkpoints honor the supplied deferrals and occur between bounded writes;
    /// computation that does not write and blocked synchronous writes cannot be
    /// interrupted. Failures can leave a partial output prefix.
    #[must_use]
    pub fn facet<T>(value: T) -> Self
    where
        T: Facet<'static> + Send + Sync + 'static,
    {
        Self::facet_with_pipeline_rows(value, |value| value)
    }

    /// Render and inspect the full value while exposing a nested collection as pipeline rows.
    #[must_use]
    pub fn facet_with_pipeline_rows<T, R>(value: T, pipeline_rows: fn(&T) -> &R) -> Self
    where
        T: Facet<'static> + Send + Sync + 'static,
        R: Facet<'static> + 'static,
    {
        Self::new(FacetCliOutput {
            value: Arc::new(value),
            pipeline_rows,
        })
    }

    /// Customize text while retaining Facet's JSON and pretty representations.
    ///
    /// The callback receives the value, writer, and operation's cancellation
    /// scope. It runs only for text and writes incrementally. The writer checks
    /// cancellation between bounded writes; check the scope during computation
    /// that does not write. Emission owns the final newline and flush, and an
    /// error may leave an already-written prefix.
    /// Use stream-aware styling to honor color preferences independently of
    /// automatic format selection. Use [`CliOutputValue`] to customize every format.
    #[must_use]
    pub fn facet_with_text<T, F>(value: T, write_text: F) -> Self
    where
        T: Facet<'static> + Send + Sync + 'static,
        F: Fn(&T, &mut dyn Write, &CancellationScope) -> eyre::Result<()> + Send + Sync + 'static,
    {
        Self::new(FacetWithTextCliOutput {
            value: Arc::new(value),
            write_text,
        })
    }

    /// Retain the original provenance and limits while presenting a typed Ok.
    pub fn success_view(&self) -> eyre::Result<Option<Self>> {
        self.value
            .as_deref()
            .and_then(CliOutputValue::success)
            .map(|output| self.clone_value().project_facet_output(output))
            .transpose()
    }

    /// Inspect the structured output without rendering or consuming it.
    pub fn peek_facet(&self) -> Option<Peek<'_, 'static>> {
        self.value.as_deref()?.peek_facet()
    }

    /// Inspect the collection declared for pipeline operations.
    pub fn peek_facet_rows(&self) -> Option<Peek<'_, 'static>> {
        self.value.as_deref()?.peek_facet_rows()
    }

    /// Borrow a typed subvalue while keeping the original output alive.
    /// The projection must consistently select the same part of the immutable value.
    ///
    /// # Errors
    /// Returns an error when the source or the projected value is unavailable.
    pub fn view_facet<F>(self, project: F) -> eyre::Result<Self>
    where
        F: for<'a> Fn(Peek<'a, 'static>) -> Option<Peek<'a, 'static>> + Send + Sync + 'static,
    {
        self.view_facet_from(project, false)
    }

    /// Borrow a typed view of the declared pipeline rows, keeping the source alive.
    pub fn view_facet_rows<F>(self, project: F) -> eyre::Result<Self>
    where
        F: for<'a> Fn(Peek<'a, 'static>) -> Option<Peek<'a, 'static>> + Send + Sync + 'static,
    {
        self.view_facet_from(project, true)
    }

    fn retain_receipt(&mut self) {
        if let Some(handle) = &self.live_handle {
            self.historical_receipt = Some(handle.descriptor());
        }
        if let Some(mut resource) = self.historical_receipt.clone() {
            if resource.required_rights.is_empty() {
                resource.required_rights =
                    vec![cloud_terrastodon_execution::ResourceCapabilityRight::Read];
            }
            if !self.provenance.resources.contains(&resource) {
                self.provenance.resources.push(resource);
            }
        }
    }
    fn view_facet_from<F>(mut self, project: F, pipeline_rows: bool) -> eyre::Result<Self>
    where
        F: for<'a> Fn(Peek<'a, 'static>) -> Option<Peek<'a, 'static>> + Send + Sync + 'static,
    {
        let Some(source) = self.value.take() else {
            eyre::bail!("command output has no Facet value to project");
        };
        let view = FacetOutputView {
            source,
            project,
            pipeline_rows,
        };
        eyre::ensure!(
            view.peek_facet().is_some(),
            "command output projection is unavailable"
        );
        self.value = Some(Arc::new(view));
        self.retain_receipt();
        self.live_handle = None;
        Ok(self)
    }

    /// Replace the renderer with a Facet projection of its structured value.
    /// Preserve the deferred command result and required emission policy.
    ///
    /// # Errors
    /// Returns an error when there is no Facet value or the projection fails.
    pub fn project_facet<T>(
        self,
        project: impl FnOnce(Peek<'_, 'static>) -> eyre::Result<T>,
    ) -> eyre::Result<Self>
    where
        T: Facet<'static> + Send + Sync + 'static,
    {
        self.project_facet_value(Self::peek_facet, project, Self::facet)
    }

    /// Use an already evaluated Facet projection without materializing it again.
    /// The input retains its format, deferred result, and required emission policy.
    pub fn project_facet_output(mut self, projection: Self) -> eyre::Result<Self> {
        self.provenance = self.provenance.join(&projection.provenance);
        self.retain_receipt();
        self.live_handle = projection.live_handle;
        self.historical_receipt = projection.historical_receipt.or(self.historical_receipt);
        let Self { value, result, .. } = projection;
        result?;
        eyre::ensure!(
            value
                .as_deref()
                .and_then(CliOutputValue::peek_facet)
                .is_some(),
            "command output projection has no Facet value"
        );
        self.value = value;
        Ok(self)
    }

    /// Project the structured value and customize the new value's text rendering.
    /// Preserve the deferred command result and required emission policy.
    ///
    /// # Errors
    /// Returns an error when there is no Facet value or the projection fails.
    pub fn project_facet_with_text<T, F>(
        self,
        project: impl FnOnce(Peek<'_, 'static>) -> eyre::Result<T>,
        write_text: F,
    ) -> eyre::Result<Self>
    where
        T: Facet<'static> + Send + Sync + 'static,
        F: Fn(&T, &mut dyn Write, &CancellationScope) -> eyre::Result<()> + Send + Sync + 'static,
    {
        self.project_facet_value(Self::peek_facet, project, |value| {
            Self::facet_with_text(value, write_text)
        })
    }

    /// Operate on the declared pipeline rows and replace the output with the result.
    /// Commands without a declared projection use the entire structured value.
    ///
    /// # Errors
    /// Returns an error when there is no Facet value or the projection fails.
    pub fn project_facet_rows<T>(
        self,
        project: impl FnOnce(Peek<'_, 'static>) -> eyre::Result<T>,
    ) -> eyre::Result<Self>
    where
        T: Facet<'static> + Send + Sync + 'static,
    {
        self.project_facet_value(Self::peek_facet_rows, project, Self::facet)
    }

    fn project_facet_value<T>(
        mut self,
        peek: for<'a> fn(&'a Self) -> Option<Peek<'a, 'static>>,
        project: impl FnOnce(Peek<'_, 'static>) -> eyre::Result<T>,
        render: impl FnOnce(T) -> Self,
    ) -> eyre::Result<Self>
    where
        T: Facet<'static> + Send + Sync + 'static,
    {
        let Some(value) = peek(&self) else {
            eyre::bail!("command output has no Facet value to project");
        };
        let value = project(value)?;
        self.value = render(value).value;
        self.retain_receipt();
        self.live_handle = None;
        Ok(self)
    }

    /// Inspect a deferred failure without taking it away from the original emitter.
    pub fn failure(&self) -> Option<&eyre::Report> {
        self.result.as_ref().err()
    }

    /// Add context to a deferred error without replacing the output, its
    /// disclosure restrictions, or the requirement to finish emission.
    #[must_use]
    pub fn map_failure(mut self, map: impl FnOnce(eyre::Report) -> eyre::Report) -> Self {
        self.result = self.result.map_err(map);
        self
    }

    /// Report whether emission is followed by a command error.
    pub fn is_failure(&self) -> bool {
        self.result.is_err()
    }

    /// Consume the output and return its deferred command result without rendering.
    pub fn into_result(self) -> eyre::Result<()> {
        self.result
    }

    /// Return a command result after its output has been written and flushed.
    ///
    /// This supports commands such as REST requests which show an unsuccessful
    /// response before returning an error. The result is not part of the output.
    #[must_use]
    pub fn with_result(mut self, result: eyre::Result<()>) -> Self {
        self.result = result;
        self
    }

    /// Finish emitting a report already owed by completed work, even if cancelled.
    ///
    /// Applies to [`Self::emit`] and [`Self::write_to`], including their final
    /// flush. Preview rendering remains cancellable. This does not keep an async
    /// handler alive: callers that own shutdown must still disable automatic
    /// cancellation and drain their work before returning the report.
    #[must_use]
    pub fn with_required_emission(mut self, reason: &'static str) -> Self {
        self.required_emission = Some(reason);
        self
    }

    /// Collect a finite output preview without adding a newline or flushing.
    ///
    /// An omitted format or `auto` uses the command's default, then falls back to
    /// text for terminals and JSON for pipes.
    /// Terminal status controls format selection; renderers detect color support
    /// from stdout and the environment. This method buffers the whole output and
    /// ignores the result from [`Self::with_result`]. Use [`Self::write_to`] for
    /// streaming producers.
    ///
    /// # Errors
    /// Returns rendering, cancellation, or invalid UTF-8 errors.
    pub fn render(
        &self,
        requested_format: Option<OutputFormat>,
        stdout_is_terminal: bool,
        cancellation: &CancellationScope,
    ) -> eyre::Result<Option<String>> {
        let Some(output) = &self.value else {
            return Ok(None);
        };
        let format = self.resolve_format(requested_format, stdout_is_terminal);
        let mut bytes = Vec::new();
        cancellation.bail_if_cancelled()?;
        let mut write = || {
            output.write_to(
                format,
                &mut CancellableWriter::new(&mut bytes, cancellation),
                cancellation,
            )
        };
        if format == OutputFormat::Ansi {
            super::write_facet::STYLED_PREVIEW.sync_scope((), write)?;
        } else {
            write()?;
        }
        cancellation.bail_if_cancelled()?;
        let text = String::from_utf8(bytes).wrap_err("command output was not valid UTF-8")?;
        let text = if format == OutputFormat::Text
            && !stdout_is_terminal
            && super::write_facet::STYLED_PREVIEW.try_with(|_| ()).is_err()
        {
            strip_ansi_preserving_crlf(text)
        } else {
            text
        };
        Ok(Some(text))
    }

    /// Collect a GUI preview with Facet's color spans, even when stdout is redirected.
    /// The consumer must interpret or strip terminal escapes before display and copying.
    /// Custom text renderers retain their own formatting. JSON remains plain.
    pub fn render_styled_preview(
        &self,
        format: OutputFormat,
        cancellation: &CancellationScope,
    ) -> eyre::Result<Option<String>> {
        super::write_facet::STYLED_PREVIEW
            .sync_scope((), || self.render(Some(format), false, cancellation))
    }

    /// Stream a newline-terminated value, flush, then return the command result.
    ///
    /// Cancellation is checked between bounded writes and before flushing.
    /// Already-written bytes remain written, so cancellation may leave a partial
    /// document. A blocked synchronous write or flush cannot be interrupted.
    ///
    /// # Errors
    /// Rendering, cancellation, and writer errors take precedence over a deferred
    /// command error. Otherwise returns [`Self::with_result`]'s result, including
    /// when the command has no output.
    pub fn write_to(
        self,
        requested_format: Option<OutputFormat>,
        stdout_is_terminal: bool,
        mut writer: impl Write,
        cancellation: &CancellationScope,
    ) -> eyre::Result<()> {
        let format = self.resolve_format(requested_format, stdout_is_terminal);
        let write_output = |cancellation: &CancellationScope| {
            if let Some(output) = self.value {
                let mut writer = OutputWriter::new(&mut writer, cancellation);
                cancellation.bail_if_cancelled()?;
                if format == OutputFormat::Ansi {
                    super::write_facet::STYLED_PREVIEW
                        .sync_scope((), || output.write_to(format, &mut writer, cancellation))?;
                } else {
                    output.write_to(format, &mut writer, cancellation)?;
                }
                writer.finish()?;
            }
            self.result
        };
        match self.required_emission {
            Some(reason) => cancellation.finish_required_sync(reason, |scope| write_output(&scope)),
            None => write_output(cancellation),
        }
    }

    /// Detect stdout and emit output before returning any deferred command result.
    ///
    /// Acquiring stdout's synchronous lock cannot be interrupted by cancellation.
    ///
    /// # Errors
    /// Returns rendering, cancellation, stdout-writing, or deferred command errors.
    pub fn emit(
        self,
        requested_format: Option<OutputFormat>,
        cancellation: &CancellationScope,
    ) -> eyre::Result<()> {
        let stdout = io::stdout();
        self.write_to(
            requested_format,
            stdout.is_terminal(),
            stdout.lock(),
            cancellation,
        )
    }
}

impl Default for CliOutput {
    fn default() -> Self {
        Self::none()
    }
}

fn strip_ansi_preserving_crlf(text: String) -> String {
    if !text.contains('\x1b') {
        return text;
    }
    text.split("\r\n")
        .map(strip_ansi_escapes::strip_str)
        .collect::<Vec<_>>()
        .join("\r\n")
}

#[cfg(test)]
mod lease_tests {
    use super::*;
    use cloud_terrastodon_execution::CallerPrincipal;
    use cloud_terrastodon_execution::LiveHandleId;
    use cloud_terrastodon_execution::LiveHandleRegistry;
    use cloud_terrastodon_execution::ResourceKind;
    use std::sync::atomic::AtomicBool;
    use std::sync::atomic::Ordering;
    struct Handle(LiveHandleId, AtomicBool);
    impl LiveHandle for Handle {
        fn handle_id(&self) -> LiveHandleId {
            self.0
        }
        fn descriptor(&self) -> ResourceDescriptor {
            ResourceDescriptor {
                kind: ResourceKind::LiveFileHandle,
                id: self.0.to_string(),
                owner: CallerPrincipal::Human,
                live_handle_id: Some(self.0),
                generation: 0,
                rights: vec![],
                required_rights: vec![],
                revoked: self.1.load(Ordering::SeqCst),
                label: None,
            }
        }
        fn revoke(&self) {
            self.1.store(true, Ordering::SeqCst)
        }
        fn receipt_summary(&self) -> String {
            "file".into()
        }
    }
    #[test]
    fn receipt_does_not_retain_lease() -> eyre::Result<()> {
        let registry = LiveHandleRegistry::new();
        let id = LiveHandleId::new();
        let handle: Arc<dyn LiveHandle> = Arc::new(Handle(id, AtomicBool::new(false)));
        let weak = Arc::downgrade(&handle);
        registry.register(&handle);
        let output = CliOutput::from_live_handle(
            FacetCliOutput {
                value: Arc::new(1u32),
                pipeline_rows: |v: &u32| v,
            },
            handle,
        )
        .with_disclosure(DisclosurePolicy::Hidden);
        let receipt = output.clone_receipt();
        assert!(receipt.live_handle().is_none());
        assert_eq!(
            receipt.historical_receipt().unwrap().live_handle_id,
            Some(id)
        );
        let projection = receipt
            .clone_value()
            .project_facet_output(CliOutput::facet(2u32))?
            .with_disclosure(DisclosurePolicy::ModelVisible);
        assert!(projection.provenance().has_hidden_content());
        assert!(registry.is_valid_lease(id, 0));
        assert!(registry.revoke_producer(&weak.upgrade().unwrap()));
        assert!(!registry.is_valid_lease(id, 0));
        assert!(registry.resolve_live(id).is_none());
        assert_eq!(registry.lookup(id).unwrap().generation, 1);
        assert!(output.live_handle().unwrap().descriptor().revoked);
        drop(output);
        assert!(weak.upgrade().is_none());
        assert!(registry.lookup(id).is_none());
        assert!(receipt.has_value());
        Ok(())
    }
}
