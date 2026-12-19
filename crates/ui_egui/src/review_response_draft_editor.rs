use cloud_terrastodon_execution::DenyContinuationMode;
use cloud_terrastodon_execution::DenyResponseDraft;
use cloud_terrastodon_execution::OperationAuthorizationArgumentMatch as Arguments;
use cloud_terrastodon_execution::OperationAuthorizationDecisionRequest as Request;
use cloud_terrastodon_execution::OperationAuthorizationScope as Scope;
use cloud_terrastodon_execution::OutputDisclosureChoice as Output;
use cloud_terrastodon_execution::PermitResponseDraft;
use cloud_terrastodon_execution::ReviewResponseDraft as Draft;
use cloud_terrastodon_shell::ShellRuleExpression;
use eframe::egui::Button;
use eframe::egui::DragValue;
use eframe::egui::TextEdit;
use eframe::egui::Ui;
use eyre::Result;
use eyre::bail;
use eyre::eyre;
use jiff::Error as JiffError;
use jiff::SignedDuration;
use jiff::Span;
use std::collections::BTreeMap;
use std::time::Duration;

/// Both forms survive changes of the active review decision.
pub(crate) struct ReviewResponseDraftEditor {
    pub permit: PermitResponseDraft,
    pub deny: DenyResponseDraft,
    pub is_permit: bool,
    pub defer_promotion: bool,
    // Keep editable text and scoped limits even when a single call overrides the terms.
    timespan: String,
    bounded_uses: Option<u64>,
    timeout: String,
    disclosure_locked: bool,
    save_denial: bool,
    match_fields: Vec<String>,
    permit_fields: Vec<String>,
    all_commands: bool,
}

impl ReviewResponseDraftEditor {
    pub fn new(request: &Request) -> Result<Self> {
        let Draft::Permit(permit) = Draft::allow_once(request)? else {
            bail!("Missing single-use permit");
        };
        let mut editor = Self {
            deny: DenyResponseDraft {
                reason: String::new(),
                scope: permit.scope.clone(),
                continuation: DenyContinuationMode::Continue,
            },
            bounded_uses: permit.max_uses,
            permit,
            is_permit: true,
            defer_promotion: false,
            timespan: String::new(),
            timeout: String::new(),
            disclosure_locked: false,
            save_denial: false,
            match_fields: vec![],
            permit_fields: vec![],
            all_commands: false,
        };
        editor.sync_terms()?;
        Ok(editor)
    }

    pub fn for_promotion(request: &Request) -> Result<Self> {
        let mut editor = Self::new(request)?;
        let thread = request
            .scope_context
            .thread_id
            .as_ref()
            .ok_or_else(|| eyre!("Granting future calls requires a chat ID"))?;
        editor.permit.scope = Scope::Thread(thread.clone());
        editor.permit.max_uses = None;
        editor.permit.grant_timespan = Some(Span::new().hours(8));
        Ok(editor)
    }

    pub fn restrict_disclosure(&mut self) {
        self.disclosure_locked = true;
        self.permit.output_disclosure = Output::KeepHiddenFromModel;
        self.defer_promotion = false;
    }

    fn single(&self) -> bool {
        matches!(
            self.permit.scope,
            Scope::Attempt { .. } | Scope::CellRun { .. } | Scope::ToolCall(_)
        )
    }

    // A caller can seed the typed draft before the first frame. Only populate
    // empty text fields so unfinished or invalid edits survive subsequent frames.
    fn sync_terms(&mut self) -> Result<()> {
        if !self.single() {
            self.bounded_uses = self.permit.max_uses;
        }
        if self.timespan.is_empty()
            && let Some(span) = self.permit.grant_timespan
        {
            self.timespan = span.to_string();
        }
        if self.timeout.is_empty()
            && let Some(timeout) = self.permit.execution_timeout
        {
            self.timeout = SignedDuration::try_from(timeout)?.to_string();
        }
        Ok(())
    }

    pub fn draft(&self) -> Draft {
        if self.is_permit {
            Draft::Permit(self.permit.clone())
        } else {
            Draft::Deny(self.deny.clone())
        }
    }

    pub fn saved_denial(&self, request: &Request) -> Result<Option<ShellRuleExpression>> {
        if self.is_permit || !self.save_denial {
            return Ok(None);
        }
        ShellRuleExpression::for_agent_denial(request, &self.match_fields, self.all_commands)
            .map(Some)
    }

    pub(crate) fn select_fields(
        ui: &mut Ui,
        fields: BTreeMap<String, String>,
        selected: &mut Vec<String>,
    ) {
        for (name, value) in fields {
            let mut checked = selected.contains(&name);
            if ui
                .checkbox(&mut checked, format!("{name} = {value}"))
                .changed()
            {
                if checked {
                    selected.push(name);
                } else {
                    selected.retain(|field| field != &name);
                }
            }
        }
    }

    fn show_denial_scope(&mut self, ui: &mut Ui, request: &Request) -> Result<()> {
        let fields = ShellRuleExpression::denial_arguments(request)?;
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut self.save_denial, false, "One call");
            ui.add_enabled_ui(!fields.is_empty(), |ui| {
                ui.selectable_value(&mut self.save_denial, true, "Always deny");
            });
        });
        if self.save_denial {
            ui.label(
                "Deny future agent calls in chats and notebooks when all selected arguments match.",
            );
            Self::select_fields(ui, fields, &mut self.match_fields);
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut self.all_commands, false, "This command");
                ui.selectable_value(&mut self.all_commands, true, "All commands");
            });
            if self.match_fields.is_empty() {
                bail!("Select at least one argument to match");
            }
            self.saved_denial(request)?;
        } else if fields.is_empty() {
            ui.weak("No visible arguments are available for a saved rule.");
        }
        Ok(())
    }

    fn show_scope(&mut self, ui: &mut Ui, request: &Request, force: bool) -> Result<()> {
        let once = Scope::one_call(request)?;
        if force {
            self.permit.scope = once;
            ui.label("One call");
            return Ok(());
        }
        let context = &request.scope_context;
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut self.permit.scope, once, "One call");
            if context.cell_id.is_some() {
                let cell = Scope::cell(context, request.origin, false)?;
                ui.selectable_value(&mut self.permit.scope, cell, "This cell");
            }
            if let Some(id) = &context.notebook_id {
                ui.selectable_value(
                    &mut self.permit.scope,
                    Scope::Notebook {
                        notebook_id: id.clone(),
                        origin: request.origin,
                    },
                    "This notebook",
                );
            }
            if let Some(id) = &context.thread_id {
                ui.selectable_value(
                    &mut self.permit.scope,
                    Scope::Thread(id.clone()),
                    "This chat",
                );
            }
            eyre::Ok(())
        })
        .inner
    }

    fn show_arguments(&mut self, ui: &mut Ui, request: &Request) -> Result<()> {
        if !self.single() {
            let fields = ShellRuleExpression::denial_arguments(request)?;
            if !fields.is_empty() {
                ui.collapsing("Match selected arguments", |ui| {
                    ui.label("Select fields to match. Leave all clear for an exact match.");
                    Self::select_fields(ui, fields, &mut self.permit_fields);
                });
            }
        }
        self.permit.argument_match = if self.single() || self.permit_fields.is_empty() {
            Arguments::StructurallyEquivalent(
                request
                    .canonical_arguments
                    .clone()
                    .ok_or_else(|| eyre!("Missing canonical arguments"))?,
            )
        } else {
            Arguments::selected_fields(request, &self.permit_fields)?
        };
        Ok(())
    }

    fn span_input(
        ui: &mut Ui,
        label: &str,
        hint: &'static str,
        text: &mut String,
    ) -> Result<Option<Span>, JiffError> {
        ui.horizontal_wrapped(|ui| {
            let label = ui.label(label);
            ui.add(
                TextEdit::singleline(text)
                    .desired_width(166.0)
                    .hint_text(hint),
            )
            .labelled_by(label.id);
        });
        if text.trim().is_empty() {
            Ok(None)
        } else {
            text.trim().parse().map(Some)
        }
    }

    fn show_terms(&mut self, ui: &mut Ui, request: &Request, mut errors: Vec<String>) -> bool {
        if let Err(error) = self.show_arguments(ui, request) {
            errors.push(error.to_string());
        }
        if self.single() {
            self.permit.grant_timespan = None;
            self.permit.max_uses = Some(1);
        } else {
            ui.horizontal_wrapped(|ui| {
                let mut limited = self.bounded_uses.is_some();
                if ui.checkbox(&mut limited, "Limit uses").changed() {
                    self.bounded_uses = limited.then_some(1);
                }
                if let Some(uses) = &mut self.bounded_uses {
                    ui.add(DragValue::new(uses).range(1..=u64::MAX));
                }
            });
            self.permit.max_uses = self.bounded_uses;
            match Self::span_input(
                ui,
                "Grant timespan",
                "PT1H or empty for no expiry",
                &mut self.timespan,
            ) {
                Ok(span) => self.permit.grant_timespan = span,
                Err(error) => errors.push(format!("Grant timespan · {error}")),
            }
        }
        match Self::span_input(
            ui,
            "Execution timeout",
            "PT30S or empty for default",
            &mut self.timeout,
        )
        .and_then(|span| span.map(Duration::try_from).transpose())
        {
            Ok(timeout) => self.permit.execution_timeout = timeout,
            Err(error) => errors.push(format!("Execution timeout · {error}")),
        }
        ui.horizontal_wrapped(|ui| {
            ui.label("Note");
            let note = self.permit.note.get_or_insert_default();
            ui.add(TextEdit::singleline(note).desired_width(166.0));
            if note.is_empty() {
                self.permit.note = None;
            }
        });
        if let Err(validation) = self.permit.validate() {
            errors.extend(validation);
        }
        for error in &errors {
            ui.colored_label(ui.visuals().error_fg_color, error);
        }
        errors.is_empty()
    }

    /// A promotion only grants future calls. It does not change the completed
    /// invocation or decide whether to disclose its output.
    pub fn show_promotion(&mut self, ui: &mut Ui, request: &Request) -> bool {
        if !self.is_permit
            || !matches!(&self.permit.scope, Scope::Thread(id)
            if request.scope_context.thread_id.as_ref() == Some(id))
        {
            ui.colored_label(
                ui.visuals().error_fg_color,
                "A future permit must target this chat",
            );
            return false;
        }
        ui.label("This chat");
        let mut errors = Vec::new();
        if let Err(error) = self.sync_terms() {
            errors.push(error.to_string());
        }
        self.show_terms(ui, request, errors)
    }

    pub fn show(&mut self, ui: &mut Ui, request: &Request, force: bool) -> bool {
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut self.is_permit, true, "Permit");
            ui.selectable_value(&mut self.is_permit, false, "Deny");
        });
        if !self.is_permit {
            let mut valid = true;
            if !request.effective_caller().is_human()
                && let Err(error) = self.show_denial_scope(ui, request)
            {
                ui.colored_label(ui.visuals().error_fg_color, error.to_string());
                valid = false;
            }
            ui.label("Reason");
            ui.text_edit_multiline(&mut self.deny.reason);
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(
                    &mut self.deny.continuation,
                    DenyContinuationMode::Continue,
                    "Continue",
                );
                ui.selectable_value(
                    &mut self.deny.continuation,
                    DenyContinuationMode::Stop,
                    "Stop",
                );
            });
            return valid;
        }
        let mut errors = Vec::new();
        if let Err(error) = self.sync_terms() {
            errors.push(error.to_string());
        }
        if let Err(error) = self.show_scope(ui, request, force) {
            errors.push(error.to_string());
        }
        let valid = self.show_terms(ui, request, errors);
        if request.scope_context.tool_call_id.is_some() {
            if self.disclosure_locked {
                ui.label("Keep hidden");
            } else {
                ui.horizontal_wrapped(|ui| {
                    for (value, label) in [
                        (Output::ShareAutomatically, "Share automatically"),
                        (Output::ReviewOutputFirst, "Review output first"),
                        (Output::KeepHiddenFromModel, "Keep hidden"),
                    ] {
                        ui.selectable_value(&mut self.permit.output_disclosure, value, label);
                    }
                });
            }
        }
        if self.single()
            && !force
            && request.scope_context.tool_call_id.is_some()
            && request.scope_context.thread_id.is_some()
            && self.permit.output_disclosure == Output::ReviewOutputFirst
        {
            ui.checkbox(
                &mut self.defer_promotion,
                "Decide future permissions after results",
            );
        } else {
            self.defer_promotion = false;
        }
        valid
    }

    pub fn submit(ui: &mut Ui, valid: bool) -> bool {
        ui.add_enabled(valid, Button::new("Submit")).clicked()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_execution::ExecutionOrigin;
    use cloud_terrastodon_execution::FieldProvenancePath;
    use cloud_terrastodon_execution::OperationAuthorizationDecision as Decision;
    use cloud_terrastodon_execution::OperationAuthorizationDecisionLog as Log;
    use cloud_terrastodon_execution::OperationAuthorizationScopeContext as ScopeContext;
    use cloud_terrastodon_execution::ValueProvenance;
    use cloud_terrastodon_shell::AgentApprovalRule;
    use cloud_terrastodon_shell::AgentApprovalStore;
    use cloud_terrastodon_shell::CloudTerrastodonShellExpression;
    use cloud_terrastodon_shell::ReviewSubmission;
    use cloud_terrastodon_shell::agent_chat::ChatReviewChoice;
    use eframe::egui::Context;
    use eframe::egui::Event;
    use eframe::egui::Key;
    use eframe::egui::Modifiers;
    use eframe::egui::RawInput;
    use eframe::egui::accesskit::Action;
    use eframe::egui::accesskit::ActionRequest;
    use eframe::egui::accesskit::Node;
    use eframe::egui::accesskit::NodeId;
    use eframe::egui::accesskit::TreeId;
    use jiff::Timestamp;

    fn chat() -> ScopeContext {
        ScopeContext::default()
            .with_thread_id("chat")
            .with_tool_call_id("call")
    }

    struct Form {
        ctx: Context,
        request: Request,
        editor: ReviewResponseDraftEditor,
        nodes: Vec<(NodeId, Node)>,
        submitted: Option<Draft>,
    }

    impl Form {
        fn new(context: ScopeContext) -> Result<Self> {
            let expression: CloudTerrastodonShellExpression = "echo hello".parse()?;
            let request = expression
                .review_notebook_with_variables(&Default::default())?
                .unwrap()[0]
                .to_decision_request(ExecutionOrigin::Agent, context);
            let ctx = Context::default();
            ctx.enable_accesskit();
            Ok(Self {
                ctx,
                editor: ReviewResponseDraftEditor::new(&request)?,
                request,
                nodes: Vec::new(),
                submitted: None,
            })
        }

        fn frame(&mut self, events: Vec<Event>) {
            let mut output = self.ctx.run_ui(
                RawInput {
                    events,
                    ..Default::default()
                },
                |ui| {
                    let valid = self.editor.show(ui, &self.request, false);
                    if ReviewResponseDraftEditor::submit(ui, valid) {
                        self.submitted = Some(self.editor.draft());
                    }
                },
            );
            output.textures_delta.clear();
            self.nodes = output.platform_output.accesskit_update.unwrap().nodes;
        }

        fn shows(&self, text: &str) -> bool {
            self.nodes
                .iter()
                .any(|(_, node)| node.label().or(node.value()) == Some(text))
        }

        fn interact(&mut self, action: Action, target: &str) {
            let target_node = self
                .nodes
                .iter()
                .find(|(_, node)| {
                    node.label() == Some(target) || node.placeholder() == Some(target)
                })
                .unwrap_or_else(|| panic!("Missing widget {target}"))
                .0;
            self.frame(vec![Event::AccessKitActionRequest(ActionRequest {
                action,
                target_tree: TreeId::ROOT,
                target_node,
                data: None,
            })]);
        }

        fn click(&mut self, label: &str) {
            self.interact(Action::Click, label);
        }

        fn replace(&mut self, hint: &str, value: &str) {
            self.interact(Action::Focus, hint);
            self.frame(vec![
                Event::Key {
                    key: Key::A,
                    physical_key: Some(Key::A),
                    pressed: true,
                    repeat: false,
                    modifiers: Modifiers::COMMAND,
                },
                Event::Text(value.into()),
            ]);
        }

        fn submit(&mut self) -> Result<ReviewSubmission> {
            self.click("Submit");
            let mut submission = ReviewSubmission::notebook();
            submission.answer(
                0,
                &self.request,
                self.submitted
                    .take()
                    .expect("Submit must accept the visible form"),
                vec![],
                self.editor.saved_denial(&self.request)?,
            )?;
            Ok(submission)
        }
    }

    #[test]
    fn scoped_limits_survive_single_call_and_denial_then_submit_unlimited() -> Result<()> {
        for (context, scope, label) in [
            (chat(), Scope::Thread("chat".into()), "This chat"),
            (
                ScopeContext::default()
                    .with_notebook_id("book")
                    .with_cell_id("cell")
                    .with_new_cell_run("digest".into()),
                Scope::Notebook {
                    notebook_id: "book".into(),
                    origin: ExecutionOrigin::Agent,
                },
                "This notebook",
            ),
        ] {
            let mut form = Form::new(context)?;
            let hour = Span::new().hours(1);
            form.editor.permit.scope = scope.clone();
            form.editor.permit.grant_timespan = Some(hour);
            form.editor.permit.max_uses = Some(3);
            form.editor.permit.note = Some("keep".into());
            form.editor.deny.reason = "reason".into();
            form.frame(vec![]);
            assert!(form.shows("Permit") && form.shows("Deny") && form.shows("Submit"));
            assert!(!form.shows("Allow once"));
            assert!(form.shows("Limit uses") && form.shows("PT1H"));
            assert_eq!(
                form.editor.permit.grant_timespan.unwrap().fieldwise(),
                hour.fieldwise()
            );
            for output in ["Share automatically", "Review output first", "Keep hidden"] {
                assert_eq!(
                    form.shows(output),
                    form.request.scope_context.tool_call_id.is_some()
                );
            }

            form.click("One call");
            assert_eq!(form.editor.permit.scope, Scope::one_call(&form.request)?);
            assert_eq!(form.editor.permit.max_uses, Some(1));
            assert!(form.editor.permit.grant_timespan.is_none());
            form.click("Deny");
            assert!(form.shows("reason"));
            form.click("Permit");
            form.click(label);
            assert_eq!(form.editor.permit.max_uses, Some(3));
            assert_eq!(
                form.editor.permit.grant_timespan.unwrap().fieldwise(),
                hour.fieldwise()
            );
            form.click("Limit uses");
            form.click("One call");
            form.click(label);
            assert_eq!(form.editor.permit.max_uses, None);

            let log = Log::in_memory();
            form.submit()?.submit(&log, None)?;
            for _ in 0..4 {
                let Decision::Permit(grant) = log.evaluate_at(&form.request, Timestamp::now())?
                else {
                    panic!("The unlimited permit should cover more than three uses");
                };
                assert_eq!(grant.scope, scope);
                assert_eq!(grant.max_uses, None);
                assert_eq!(grant.note.as_deref(), Some("keep"));
                assert_eq!(grant.grant_timespan.unwrap().fieldwise(), hour.fieldwise());
            }
        }
        Ok(())
    }

    #[test]
    fn invalid_time_fields_block_submit_until_corrected() -> Result<()> {
        let mut form = Form::new(chat())?;
        form.frame(vec![]);
        form.click("This chat");
        let grant = "PT1H or empty for no expiry";
        let timeout = "PT30S or empty for default";
        form.replace(grant, "bad span");
        form.replace(timeout, "PT0S");
        form.click("Submit");
        assert!(form.submitted.is_none());
        let diagnostic = "bad span".parse::<Span>().unwrap_err();
        assert!(form.shows(&format!("Grant timespan · {diagnostic}")));
        assert!(form.shows("Execution timeout must be positive"));
        form.replace(grant, "PT1H");
        form.replace(timeout, "-PT5M");
        form.click("Submit");
        assert!(form.submitted.is_none());
        form.replace(timeout, "PT30S");
        form.click("Deny");
        form.click("Permit");
        let log = Log::in_memory();
        form.submit()?.submit(&log, None)?;
        let Decision::Permit(grant) = log.inspect_at(&form.request, Timestamp::now())? else {
            panic!("Missing corrected permit");
        };
        assert_eq!(grant.execution_timeout, Some(Duration::from_secs(30)));
        assert_eq!(
            grant.grant_timespan.unwrap().fieldwise(),
            Span::new().hours(1).fieldwise()
        );
        Ok(())
    }

    #[test]
    fn scope_and_argument_errors_prevent_submitting_a_stale_grant() -> Result<()> {
        let mut form = Form::new(chat())?;
        form.frame(vec![]);
        form.click("This chat");
        let original = form.request.clone();
        form.request.scope_context.thread_id = None;
        form.request.scope_context.cell_id = Some("orphan".into());
        form.request.canonical_arguments = None;
        form.frame(vec![]);
        assert!(form.shows("cell scope requires a notebook ID"));
        assert!(form.shows("Missing canonical arguments"));
        form.click("Submit");
        assert!(form.submitted.is_none());
        form.request = original;
        form.frame(vec![]);
        let log = Log::in_memory();
        form.submit()?.submit(&log, None)?;
        assert!(matches!(
            log.inspect_at(&form.request, Timestamp::now())?,
            Decision::Permit(_)
        ));
        Ok(())
    }

    #[test]
    fn persistent_denial_requires_an_explicit_visible_match() -> Result<()> {
        let mut form = Form::new(chat())?;
        form.frame(vec![]);
        form.click("Deny");
        assert!(form.editor.saved_denial(&form.request)?.is_none());
        form.click("Always deny");
        form.click("Submit");
        assert!(form.submitted.is_none());
        assert!(form.shows("Select at least one argument to match"));
        let text = form
            .nodes
            .iter()
            .filter_map(|(_, node)| node.label())
            .find(|label| label.starts_with("text = "))
            .unwrap()
            .to_owned();
        form.click(&text);
        form.click("Stop");
        form.click("Permit");
        assert!(form.editor.saved_denial(&form.request)?.is_none());
        form.click("Deny");
        form.request.argument_provenance.insert(
            FieldProvenancePath::parse("text")?,
            ValueProvenance::new().mark_hidden(),
        );
        form.frame(vec![]);
        assert!(form.shows("Choose at least one visible field"));
        form.click("Submit");
        assert!(form.submitted.is_none());
        form.request.argument_provenance.clear();
        form.frame(vec![]);
        let directory = tempfile::tempdir()?;
        let store = AgentApprovalStore::new(directory.path().into());
        let count = store.load()?.shell_rules().len();
        let submission = form.submit()?;
        assert_eq!(submission.denial().unwrap().1, DenyContinuationMode::Stop);
        submission.submit(&Log::in_memory(), Some(&store))?;
        assert_eq!(store.load()?.shell_rules().len(), count + 1);
        Ok(())
    }

    #[test]
    fn hidden_inputs_default_to_withheld_output_and_policy_can_lock_it() -> Result<()> {
        let mut form = Form::new(chat())?;
        form.request.argument_provenance.insert(
            FieldProvenancePath::parse("text")?,
            ValueProvenance::new().mark_hidden(),
        );
        form.editor = ReviewResponseDraftEditor::new(&form.request)?;
        form.frame(vec![]);
        assert_eq!(
            form.editor.permit.output_disclosure,
            Output::KeepHiddenFromModel
        );
        form.click("Review output first");
        form.click("Decide future permissions after results");
        assert!(form.editor.defer_promotion);
        form.editor.restrict_disclosure();
        form.frame(vec![]);
        assert!(form.shows("Keep hidden"));
        assert!(!form.shows("Share automatically"));
        assert!(!form.editor.defer_promotion);
        let submission = form.submit()?;
        assert!(matches!(
            submission.choice(AgentApprovalRule::Allow)?,
            ChatReviewChoice::Run {
                sharing: AgentApprovalRule::Deny,
                ..
            }
        ));
        submission.submit(&Log::in_memory(), None)?;
        Ok(())
    }
}
