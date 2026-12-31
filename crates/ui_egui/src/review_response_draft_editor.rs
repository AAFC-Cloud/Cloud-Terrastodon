use cloud_terrastodon_execution::CanonicalOperationArguments;
use cloud_terrastodon_execution::DenyContinuationMode;
use cloud_terrastodon_execution::DenyResponseDraft;
use cloud_terrastodon_execution::OperationAuthorizationArgumentMatch as Arguments;
use cloud_terrastodon_execution::OperationAuthorizationDecisionRequest as Request;
use cloud_terrastodon_execution::OperationAuthorizationScope as Scope;
use cloud_terrastodon_execution::OutputDisclosureChoice as Output;
use cloud_terrastodon_execution::PermitResponseDraft;
use cloud_terrastodon_execution::PipelineInputMatch;
use cloud_terrastodon_execution::ReviewResponseDraft as Draft;
use cloud_terrastodon_shell::ShellRuleExpression;
use cloud_terrastodon_ui_shell::shell_checkbox::ShellCheckbox;
use eframe::egui::Button;
use eframe::egui::ComboBox;
use eframe::egui::DragValue;
use eframe::egui::TextEdit;
use eframe::egui::Ui;
use eyre::Result;
use eyre::bail;
use eyre::ensure;
use eyre::eyre;
use jiff::Error as JiffError;
use jiff::SignedDuration;
use jiff::Span;
use jiff::Timestamp;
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
    match_groups: Vec<Vec<String>>,
    denial_duration: String,
    denial_until: Option<Timestamp>,
    denial_message: String,
    denial_preview: Option<ShellRuleExpression>,
    denial_arguments: BTreeMap<String, String>,
    permit_fields: Vec<String>,
    reviewed_fields: Option<Vec<String>>,
    permit_fields_locked: bool,
    reviewed_arguments: CanonicalOperationArguments,
    reviewed_pipeline_match: Option<PipelineInputMatch>,
    pin_pipeline_input: bool,
    reviewed_operation: String,
    reviewed_argument_shapes: Vec<String>,
    all_commands: bool,
}

impl ReviewResponseDraftEditor {
    pub fn new(request: &Request) -> Result<Self> {
        let Draft::Permit(permit) = Draft::allow_once(request)? else {
            bail!("Missing single-use permit");
        };
        let reviewed_pipeline_match = permit.pipeline_match.clone();
        let pin_pipeline_input = request.pipeline_input.is_some();
        let reviewed_fields = Self::visible_permit_fields(request)?
            .map(|fields| fields.into_keys().collect::<Vec<_>>());
        let reviewed_arguments = request
            .canonical_arguments
            .clone()
            .ok_or_else(|| eyre!("Missing canonical arguments"))?;
        let mut editor = Self {
            deny: DenyResponseDraft {
                reason: String::new(),
                scope: permit.scope.clone(),
                continuation: DenyContinuationMode::Continue,
            },
            // A single-call draft needs one use, but that is not a reusable limit.
            bounded_uses: None,
            permit,
            is_permit: true,
            defer_promotion: false,
            timespan: String::new(),
            timeout: String::new(),
            disclosure_locked: false,
            save_denial: false,
            match_groups: vec![vec![]],
            denial_duration: String::new(),
            denial_until: None,
            denial_message: "Command execution was explicitly denied by a rule.".to_owned(),
            denial_preview: None,
            denial_arguments: ShellRuleExpression::denial_arguments(request)?,
            permit_fields: reviewed_fields.clone().unwrap_or_default(),
            permit_fields_locked: reviewed_fields.is_none(),
            reviewed_fields,
            reviewed_arguments,
            reviewed_pipeline_match,
            pin_pipeline_input,
            reviewed_operation: request.operation.clone(),
            reviewed_argument_shapes: request.argument_shapes.clone(),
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

    fn validate_reviewed_identity(&self, request: &Request) -> Result<()> {
        ensure!(
            self.reviewed_operation == request.operation
                && self.reviewed_argument_shapes == request.argument_shapes,
            "The reviewed command or argument schema changed; reopen this review"
        );
        Ok(())
    }

    pub fn preview_denial(&self) -> Option<ShellRuleExpression> {
        if self.save_denial && !self.is_permit {
            self.denial_preview.clone()
        } else {
            None
        }
    }

    pub fn saved_denial(&self, request: &Request) -> Result<Option<ShellRuleExpression>> {
        self.validate_reviewed_identity(request)?;
        if self.is_permit || !self.save_denial {
            return Ok(None);
        }
        ShellRuleExpression::for_agent_denial_groups(
            request,
            &self.match_groups,
            self.all_commands,
            self.denial_until,
            Some(&self.denial_message),
        )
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
                .add(ShellCheckbox::new(
                    &mut checked,
                    format!("{name} = {value}"),
                ))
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
        let fields = &self.denial_arguments;
        let visible = !request.has_hidden_inputs()
            && request.canonical_arguments.as_ref() == Some(&self.reviewed_arguments);
        if !visible && self.save_denial {
            bail!("Choose at least one visible field");
        }
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut self.save_denial, false, "One call");
            ui.add_enabled_ui(visible && !fields.is_empty(), |ui| {
                ui.selectable_value(&mut self.save_denial, true, "Save denial rule");
            });
        });
        if self.save_denial {
            let before = (
                self.match_groups.clone(),
                self.all_commands,
                self.denial_duration.clone(),
            );
            ui.label(
                "Deny agent calls matching any group. All checked arguments in a group must match.",
            );
            let mut remove = None;
            let count = self.match_groups.len();
            for (i, group) in self.match_groups.iter_mut().enumerate() {
                ui.push_id(("deny-group", i), |ui| {
                    if i > 0 {
                        ui.strong("OR");
                    }
                    Self::select_fields(ui, fields.clone(), group);
                    if count > 1 && ui.small_button("Remove group").clicked() {
                        remove = Some(i);
                    }
                });
            }
            if let Some(i) = remove {
                self.match_groups.remove(i);
            }
            if ui.button("+ OR group").clicked() {
                self.match_groups.push(Vec::new());
            }
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut self.all_commands, false, "This command");
                ui.selectable_value(&mut self.all_commands, true, "All commands");
            });
            ui.label("Saved rule message");
            let changed = ui.text_edit_singleline(&mut self.denial_message).changed();
            Self::show_duration_preset(ui, &mut self.denial_duration);
            let span = Self::span_input(
                ui,
                "Denial timespan",
                "PT1H or empty for no expiry",
                &mut self.denial_duration,
            );
            if changed
                || before.0 != self.match_groups
                || before.1 != self.all_commands
                || before.2 != self.denial_duration
            {
                self.denial_preview = None;
                if before.2 != self.denial_duration {
                    self.denial_until = None;
                }
            }
            Self::update_expiry(ui, span?, &mut self.denial_until)?;
            if self.match_groups.iter().any(Vec::is_empty) {
                bail!("Select at least one argument to match");
            }
            if self.denial_preview.is_none() {
                self.denial_preview = self.saved_denial(request)?;
            }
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
            // Global is deliberately origin-separated. Never expose an
            // unqualified Global grant from the one-invocation review.
            let caller = request.effective_caller();
            if caller.origin() == request.origin
                && !(caller.chat_id().is_some()
                    && caller.origin() == cloud_terrastodon_execution::ExecutionOrigin::User)
            {
                ui.selectable_value(
                    &mut self.permit.scope,
                    Scope::GlobalForOrigin(request.origin),
                    "Global (this origin)",
                );
            }
            eyre::Ok(())
        })
        .inner?;
        ensure!(
            self.permit.scope == Scope::one_call(request)?
                || matches!(
                    self.permit.scope,
                    Scope::Cell { .. }
                        | Scope::Notebook { .. }
                        | Scope::Thread(_)
                        | Scope::GlobalForOrigin(_)
                ),
            "Choose a scope offered by this review"
        );
        ensure!(
            self.permit
                .scope
                .matches_for_caller(&request.effective_caller(), context),
            "The selected scope does not cover the reviewed caller and invocation"
        );
        if let Scope::GlobalForOrigin(origin) = &self.permit.scope {
            ui.colored_label(ui.visuals().warn_fg_color,
                format!("Global scope: matching calls to this command across conversations and notebooks for {origin}."));
        }
        Ok(())
    }

    /// Top-level canonical argument keys are the selectable units. Nested
    /// structures are pinned as a whole, including nulls. If any key is not
    /// addressable or content is unavailable, permit selection is exact-only.
    fn visible_permit_fields(request: &Request) -> Result<Option<BTreeMap<String, String>>> {
        let canonical = request
            .canonical_arguments
            .as_ref()
            .ok_or_else(|| eyre!("Missing canonical arguments"))?;
        if request.has_hidden_inputs()
            || request
                .presented_arguments
                .as_ref()
                .is_some_and(|presentation| {
                    presentation
                        .slots
                        .iter()
                        .any(|slot| slot.unresolved_note.is_some())
                })
        {
            return Ok(None);
        }
        let Some(object) = canonical.value.as_object() else {
            return Ok(None);
        };
        let mut fields = BTreeMap::new();
        for (name, value) in object.iter() {
            let name = name.as_str();
            if name.is_empty() || name.contains('.') {
                return Ok(None);
            }
            fields.insert(name.to_owned(), facet_json::to_string(value)?);
        }
        Ok(Some(fields))
    }

    fn editable_permit_fields(
        &self,
        request: &Request,
    ) -> Result<Option<BTreeMap<String, String>>> {
        self.validate_reviewed_identity(request)?;
        let available = Self::visible_permit_fields(request)?;
        match (&self.reviewed_fields, available) {
            (Some(reviewed), Some(fields)) => {
                ensure!(
                    reviewed.iter().eq(fields.keys()),
                    "The reviewed argument keys changed; reopen this review"
                );
                ensure!(
                    self.permit_fields
                        .iter()
                        .all(|field| fields.contains_key(field)),
                    "A selected argument is no longer available; reopen this review"
                );
                Ok((!self.permit_fields_locked).then_some(fields))
            }
            // A request with hidden/unavailable arguments, or a request whose
            // visibility changed, cannot broaden its exact matcher.
            _ => Ok(None),
        }
    }

    fn effective_argument_match(&self, request: &Request) -> Result<Arguments> {
        let fields = self.editable_permit_fields(request)?;
        let exact = || -> Result<Arguments> {
            Ok(Arguments::StructurallyEquivalent(
                request
                    .canonical_arguments
                    .clone()
                    .ok_or_else(|| eyre!("Missing canonical arguments"))?,
            ))
        };
        let Some(fields) = fields.filter(|fields| !fields.is_empty()) else {
            return exact();
        };
        if self.single()
            || fields
                .keys()
                .all(|field| self.permit_fields.contains(field))
        {
            exact()
        } else if self.permit_fields.is_empty() {
            // An empty selection is unrestricted only here: this exact command
            // and a known, nonempty, fully visible reviewed argument schema.
            Ok(Arguments::AnyArguments)
        } else {
            Arguments::selected_fields(request, &self.permit_fields)
        }
    }

    fn short_id(id: &str) -> String {
        let mut chars = id.chars();
        let prefix: String = chars.by_ref().take(12).collect();
        if chars.next().is_some() {
            format!("{prefix}…")
        } else {
            id.to_owned()
        }
    }

    fn pipeline_match_checkbox_description(matcher: &PipelineInputMatch) -> String {
        match matcher {
            PipelineInputMatch::AnyInput => "Any input".to_owned(),
            PipelineInputMatch::ExactShape(shape) => format!("Exact {shape} shape"),
            PipelineInputMatch::ExactValueDigest { shape, .. } => format!("Exact {shape} digest"),
            PipelineInputMatch::ResourceIdentity { kind, id } => {
                format!("{kind:?} {}", Self::short_id(id))
            }
        }
    }

    fn pipeline_match_preview_description(matcher: Option<&PipelineInputMatch>) -> String {
        match matcher {
            None => "None (any pipeline input)".to_owned(),
            Some(PipelineInputMatch::AnyInput) => "Any input".to_owned(),
            Some(PipelineInputMatch::ExactShape(shape)) => format!("Exact shape ({shape})"),
            Some(PipelineInputMatch::ExactValueDigest { shape, .. }) => {
                format!("Exact value digest ({shape})")
            }
            Some(PipelineInputMatch::ResourceIdentity { kind, id }) => {
                format!("Resource identity ({kind:?} {id})")
            }
        }
    }

    fn show_pipeline_input(
        &mut self,
        ui: &mut Ui,
        request: &Request,
        fields: Option<&BTreeMap<String, String>>,
    ) {
        let (Some(pipeline_input), Some(reviewed_match)) =
            (&request.pipeline_input, &self.reviewed_pipeline_match)
        else {
            return;
        };
        if self.single()
            || request.has_hidden_inputs()
            || self.permit_fields_locked
            || fields.is_none()
        {
            self.permit.pipeline_match = Some(reviewed_match.clone());
            if !self.single() && request.has_hidden_inputs() {
                ui.weak("Pipeline input pinned (protected input).");
            }
            return;
        }
        if let Some(bound_field) = pipeline_input
            .bound_field
            .as_deref()
            .filter(|field| fields.is_some_and(|map| map.contains_key(*field)))
        {
            if self.permit_fields.iter().any(|field| field == bound_field) {
                self.permit.pipeline_match = Some(reviewed_match.clone());
                ui.weak(format!(
                    "Pipeline input bound to `{bound_field}` (pinned while `{bound_field}` is checked)."
                ));
            } else {
                self.permit.pipeline_match = None;
            }
        } else {
            let description = Self::pipeline_match_checkbox_description(reviewed_match);
            ui.add(ShellCheckbox::new(
                &mut self.pin_pipeline_input,
                format!("Pin pipeline input ({description})"),
            ));
            self.permit.pipeline_match = self.pin_pipeline_input.then(|| reviewed_match.clone());
        }
    }

    fn show_unowned_resource_warning(&self, ui: &mut Ui, request: &Request) {
        if self.single() {
            return;
        }
        let mut unowned = Vec::new();
        for resource in request.unowned_resources() {
            let entry = format!("{:?} {}", resource.kind, Self::short_id(&resource.id));
            if !unowned.contains(&entry) {
                unowned.push(entry);
            }
        }
        if unowned.is_empty() {
            return;
        }
        ui.colored_label(
            ui.visuals().warn_fg_color,
            format!(
                "This permit also grants access to the reviewed resource(s): {}. Other resources or streams will still require authorization.",
                unowned.join(", ")
            ),
        );
    }

    fn show_arguments(&mut self, ui: &mut Ui, request: &Request) -> Result<()> {
        // Fail closed even for a caller inspecting draft() while Submit is
        // disabled: never leave an earlier unrestricted matcher in the draft.
        self.permit.argument_match = Arguments::StructurallyEquivalent(
            request
                .canonical_arguments
                .clone()
                .unwrap_or_else(|| self.reviewed_arguments.clone()),
        );
        self.permit.pipeline_match = self.reviewed_pipeline_match.clone();
        let fields = self.editable_permit_fields(request)?;
        if fields.is_none() {
            // Once field visibility is lost, reopening is required before a
            // previously selected wildcard or partial match can be used again.
            self.permit_fields_locked = true;
        }
        if let Some(fields) = fields.as_ref().filter(|fields| !fields.is_empty()) {
            if self.single() {
                ui.label("Exact arguments (one call)");
                ui.add_enabled_ui(false, |ui| {
                    let mut all = fields.keys().cloned().collect();
                    Self::select_fields(ui, fields.clone(), &mut all);
                });
            } else {
                ui.label("Match checked arguments (all checked = exact, none = any)");
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Match all (exact)").clicked() {
                        self.permit_fields = fields.keys().cloned().collect();
                        self.pin_pipeline_input = self.reviewed_pipeline_match.is_some();
                    }
                    if ui.button("Clear all (any)").clicked() {
                        self.permit_fields.clear();
                        self.pin_pipeline_input = false;
                    }
                });
                Self::select_fields(ui, fields.clone(), &mut self.permit_fields);
            }
        } else {
            ui.label("Exact reviewed arguments (hidden, unavailable, or no selectable arguments)");
        }
        self.permit.argument_match = self.effective_argument_match(request)?;
        if matches!(self.permit.argument_match, Arguments::AnyArguments) {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                "Any arguments for this command — future matching calls can use different arguments.",
            );
        }
        self.show_pipeline_input(ui, request, fields.as_ref());
        self.show_unowned_resource_warning(ui, request);
        Ok(())
    }

    const DURATION_PRESETS: [(&str, &str); 10] = [
        ("No expiry", ""),
        ("1 min", "PT1M"),
        ("5 min", "PT5M"),
        ("10 min", "PT10M"),
        ("15 min", "PT15M"),
        ("30 min", "PT30M"),
        ("1 hour", "PT1H"),
        ("2 hours", "PT2H"),
        ("4 hours", "PT4H"),
        ("8 hours", "PT8H"),
    ];

    fn parse_span_text(text: &str) -> Result<Option<Span>, JiffError> {
        let text = text.trim();
        if text.is_empty() {
            return Ok(None);
        }
        match text.parse::<Span>() {
            Ok(span) => Ok(Some(span)),
            Err(error) => {
                // Same ISO/friendly-duration interpretation used by shell permit.
                // Calendar months/years must parse as a real Span; humantime's
                // approximations are not an acceptable fallback for expiry.
                let ambiguous = text.split(|c: char| !c.is_alphabetic()).any(|unit| {
                    matches!(
                        unit,
                        "M" | "month" | "months" | "y" | "yr" | "yrs" | "year" | "years"
                    )
                });
                if ambiguous {
                    return Err(error);
                }
                let Ok(duration) = humantime::parse_duration(text) else {
                    return Err(error);
                };
                let iso = if duration.subsec_nanos() == 0 {
                    format!("PT{}S", duration.as_secs())
                } else {
                    format!("PT{}.{:09}S", duration.as_secs(), duration.subsec_nanos())
                };
                iso.parse::<Span>().map(Some)
            }
        }
    }

    fn duration_preset(text: &str) -> Option<usize> {
        let selected = Self::parse_span_text(text).ok()?;
        Self::DURATION_PRESETS.iter().position(|(_, iso)| {
            match (selected, Self::parse_span_text(iso).ok().flatten()) {
                (None, None) => true,
                (Some(a), Some(b)) => {
                    a.fieldwise() == b.fieldwise()
                        || Duration::try_from(a)
                            .ok()
                            .zip(Duration::try_from(b).ok())
                            .is_some_and(|(a, b)| a == b)
                }
                _ => false,
            }
        })
    }

    pub(crate) fn update_expiry(
        ui: &mut Ui,
        span: Option<Span>,
        until: &mut Option<Timestamp>,
    ) -> Result<()> {
        let Some(span) = span else {
            *until = None;
            return Ok(());
        };
        let now = Timestamp::now();
        if until.is_none() {
            let end = now
                .to_zoned_datetime(jiff::tz::TimeZone::UTC)
                .checked_add(span)?
                .timestamp();
            ensure!(end > now, "Choose a positive duration");
            *until = Some(end);
        }
        if let Some(end) = *until {
            ui.weak(format!("Expires {end}"));
            ensure!(end > now, "Rule expired. Choose a new duration.");
        }
        Ok(())
    }

    pub(crate) fn show_duration_preset(ui: &mut Ui, timespan: &mut String) {
        let selected = Self::duration_preset(timespan);
        ui.horizontal_wrapped(|ui| {
            ui.label("Duration preset");
            ComboBox::from_id_salt("grant-duration-preset")
                .selected_text(selected.map_or("Custom", |index| Self::DURATION_PRESETS[index].0))
                .show_ui(ui, |ui| {
                    for (index, (label, iso)) in Self::DURATION_PRESETS.iter().enumerate() {
                        if ui
                            .selectable_label(selected == Some(index), *label)
                            .clicked()
                        {
                            *timespan = (*iso).to_owned();
                        }
                    }
                });
        });
    }

    pub(crate) fn span_input(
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
        Self::parse_span_text(text)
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
                if ui
                    .add(ShellCheckbox::new(&mut limited, "Limit uses"))
                    .changed()
                {
                    self.bounded_uses = limited.then_some(1);
                }
                if let Some(uses) = &mut self.bounded_uses {
                    ui.add(DragValue::new(uses).range(1..=u64::MAX));
                }
            });
            self.permit.max_uses = self.bounded_uses;
            Self::show_duration_preset(ui, &mut self.timespan);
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

    fn show_preview(&self, ui: &mut Ui, request: &Request, valid: bool) {
        eframe::egui::CollapsingHeader::new("Review decision preview").default_open(false).show(ui, |ui| {
            if !valid {
                ui.colored_label(ui.visuals().error_fg_color,
                    "Invalid form — Submit is disabled. Correct the fields to preview the grant.");
                return;
            }
            ui.label(format!("Command: {}", request.operation));
            if self.is_permit {
                ui.label("Typed permit (persisted grant; not a shell rule)");
                let permit = &self.permit;
                ui.label(format!("Scope: {}", permit.scope));
                let args = match &permit.argument_match {
                    Arguments::AnyArguments => "Any arguments for this command",
                    Arguments::StructurallyEquivalent(_) => "Exact reviewed arguments (no additional keys)",
                    Arguments::Fields(_) => "Match the checked argument values",
                    _ => "Existing typed argument constraint",
                };
                ui.label(format!("Arguments: {args}"));
                if !request.has_hidden_inputs()
                    && let Ok(Some(fields)) = self.editable_permit_fields(request)
                {
                    for (name, value) in fields {
                        if matches!(permit.argument_match, Arguments::StructurallyEquivalent(_))
                            || (matches!(permit.argument_match, Arguments::Fields(_)) && self.permit_fields.contains(&name))
                        {
                            ui.monospace(format!("{name} = {value}"));
                        }
                    }
                }
                ui.label(format!("Uses: {}", permit.max_uses.map_or_else(|| "Unlimited".to_owned(), |count| count.to_string())));
                ui.label(format!("Expiry: {}", permit.grant_timespan.map_or_else(|| {
                    if self.single() { "Single invocation".to_owned() } else { "No expiry".to_owned() }
                }, |span| format!("{span} after granting"))));
                ui.label(format!("Execution timeout: {}", permit.execution_timeout.map_or_else(|| "Default".to_owned(), |duration| humantime::format_duration(duration).to_string())));
                let disclosure = match permit.output_disclosure {
                    Output::ShareAutomatically => "Share automatically",
                    Output::ReviewOutputFirst => "Review output first",
                    Output::KeepHiddenFromModel => "Keep hidden from model",
                };
                ui.label(format!("Output disclosure: {disclosure}"));
                ui.label(format!(
                    "Pipeline input constraint: {}",
                    Self::pipeline_match_preview_description(permit.pipeline_match.as_ref())
                ));
                ui.label(format!("Reviewed resource grants: {}", permit.resource_grants.len()));
                ui.label(format!("Note: {}", permit.note.as_deref().unwrap_or("(none)")));
                if self.defer_promotion {
                    ui.label("Future calls: decide separately after reviewing results");
                }
            } else {
                ui.label("Typed denial for reviewed call");
                ui.label(format!("Scope: {}", self.deny.scope));
                ui.label(format!("Reason: {}", self.deny.reason));
                ui.label(format!("Continuation: {:?}", self.deny.continuation));
                ui.label("Uses, expiry, execution timeout and output disclosure: not applicable to denying this call");
                if self.save_denial && let Some(rule) = &self.denial_preview {
                    ui.strong("Additional saved denial rule (shell source)");
                    ui.monospace(rule.diagnostic_definition());
                }
            }
        });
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
        let valid = self.show_terms(ui, request, errors);
        self.show_preview(ui, request, valid);
        valid
    }

    pub fn show(&mut self, ui: &mut Ui, request: &Request, force: bool) -> bool {
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut self.is_permit, true, "Permit");
            ui.selectable_value(&mut self.is_permit, false, "Deny");
        });
        if !self.is_permit {
            let mut valid = true;
            if let Err(error) = self.validate_reviewed_identity(request) {
                ui.colored_label(ui.visuals().error_fg_color, error.to_string());
                valid = false;
            }
            if !request.effective_caller().is_human()
                && let Err(error) = self.show_denial_scope(ui, request)
            {
                ui.colored_label(ui.visuals().error_fg_color, error.to_string());
                valid = false;
            }
            let label = ui.label("Reason");
            ui.text_edit_multiline(&mut self.deny.reason)
                .labelled_by(label.id);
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
            self.show_preview(ui, request, valid);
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
                self.permit.output_disclosure = Output::KeepHiddenFromModel;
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
            ui.add(ShellCheckbox::new(
                &mut self.defer_promotion,
                "Decide future permissions after results",
            ));
        } else {
            self.defer_promotion = false;
        }
        self.show_preview(ui, request, valid);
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
            Self::from_request(request)
        }

        fn from_request(request: Request) -> Result<Self> {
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
    fn reusable_argument_matching_defaults_exact_and_requires_explicit_clear_all() -> Result<()> {
        let mut form = Form::new(chat())?;
        form.frame(vec![]);
        assert_eq!(form.editor.permit.scope, Scope::one_call(&form.request)?);
        assert_eq!(form.editor.permit.max_uses, Some(1));
        assert!(matches!(
            form.editor.permit.argument_match,
            Arguments::StructurallyEquivalent(_)
        ));
        assert!(form.shows("Review decision preview"));
        form.click("Review decision preview");
        form.click("This chat");
        assert_eq!(form.editor.permit.max_uses, None);
        assert!(matches!(
            form.editor.permit.argument_match,
            Arguments::StructurallyEquivalent(_)
        ));
        assert_eq!(
            Some(&form.editor.permit_fields),
            form.editor.reviewed_fields.as_ref()
        );
        form.click("Clear all (any)");
        assert_eq!(form.editor.permit.argument_match, Arguments::AnyArguments);
        assert!(form.shows("Arguments: Any arguments for this command"));
        form.click("One call");
        assert!(matches!(
            form.editor.permit.argument_match,
            Arguments::StructurallyEquivalent(_)
        ));
        assert_eq!(form.editor.permit.max_uses, Some(1));
        form.click("This chat");
        assert_eq!(form.editor.permit.argument_match, Arguments::AnyArguments);
        form.click("Match all (exact)");
        assert!(matches!(
            form.editor.permit.argument_match,
            Arguments::StructurallyEquivalent(_)
        ));
        Ok(())
    }

    #[test]
    fn hidden_or_changed_argument_schema_never_silently_keeps_wildcard() -> Result<()> {
        use cloud_terrastodon_execution::CanonicalOperationArguments;
        let mut form = Form::new(chat())?;
        form.frame(vec![]);
        form.click("This chat");
        form.click("Clear all (any)");
        assert_eq!(form.editor.permit.argument_match, Arguments::AnyArguments);
        form.request.argument_provenance.insert(
            FieldProvenancePath::parse("text")?,
            ValueProvenance::new().mark_hidden(),
        );
        form.frame(vec![]);
        assert!(matches!(
            form.editor.permit.argument_match,
            Arguments::StructurallyEquivalent(_)
        ));
        assert!(!form.shows("Clear all (any)"));
        form.request.argument_provenance.clear();
        form.frame(vec![]);
        assert!(matches!(
            form.editor.permit.argument_match,
            Arguments::StructurallyEquivalent(_)
        ));
        assert!(!form.shows("Clear all (any)"));
        form.request.canonical_arguments = Some(CanonicalOperationArguments::from_json_str(
            r#"{"changed": null}"#,
        )?);
        form.frame(vec![]);
        assert!(form.shows("The reviewed argument keys changed; reopen this review"));
        assert!(matches!(
            form.editor.permit.argument_match,
            Arguments::StructurallyEquivalent(_)
        ));
        form.click("Submit");
        assert!(form.submitted.is_none());
        Ok(())
    }

    #[test]
    fn partial_argument_match_checks_null_and_unaddressable_or_empty_arguments_stay_exact()
    -> Result<()> {
        use cloud_terrastodon_execution::CanonicalOperationArguments;
        let mut form = Form::new(chat())?;
        form.request.canonical_arguments = Some(CanonicalOperationArguments::from_json_str(
            r#"{"alpha":null,"beta":2}"#,
        )?);
        form.editor = ReviewResponseDraftEditor::new(&form.request)?;
        form.frame(vec![]);
        form.click("This chat");
        form.click("beta = 2");
        let Arguments::Fields(fields) = &form.editor.permit.argument_match else {
            panic!("Expected a partial typed argument matcher");
        };
        assert_eq!(fields.len(), 1);
        let mut alternate = form.request.clone();
        alternate.canonical_arguments = Some(CanonicalOperationArguments::from_json_str(
            r#"{"alpha":null,"beta":99}"#,
        )?);
        assert!(form.editor.permit.argument_match.matches(&alternate));
        alternate.canonical_arguments = Some(CanonicalOperationArguments::from_json_str(
            r#"{"beta":99}"#,
        )?);
        assert!(!form.editor.permit.argument_match.matches(&alternate));
        for json in ["{}", r#"{"cannot.address":42}"#] {
            form.request.canonical_arguments =
                Some(CanonicalOperationArguments::from_json_str(json)?);
            form.editor = ReviewResponseDraftEditor::new(&form.request)?;
            form.frame(vec![]);
            form.click("This chat");
            assert!(!form.shows("Clear all (any)"));
            assert!(matches!(
                form.editor.permit.argument_match,
                Arguments::StructurallyEquivalent(_)
            ));
        }
        Ok(())
    }

    #[test]
    fn explicit_global_grant_is_origin_separated() -> Result<()> {
        let mut form = Form::new(chat())?;
        form.frame(vec![]);
        assert_eq!(form.editor.permit.scope, Scope::one_call(&form.request)?);
        form.click("Global (this origin)");
        assert_eq!(
            form.editor.permit.scope,
            Scope::GlobalForOrigin(ExecutionOrigin::Agent)
        );
        assert_eq!(form.editor.permit.max_uses, None);
        assert!(matches!(
            form.editor.permit.argument_match,
            Arguments::StructurallyEquivalent(_)
        ));
        let log = Log::in_memory();
        form.submit()?.submit(&log, None)?;
        let mut another = form.request.clone();
        another.caller = None;
        another.scope_context = ScopeContext::default()
            .with_thread_id("another-chat")
            .with_tool_call_id("another-call");
        assert!(matches!(
            log.inspect_at(&another, Timestamp::now())?,
            Decision::Permit(_)
        ));
        another.origin = ExecutionOrigin::User;
        assert!(!matches!(
            log.inspect_at(&another, Timestamp::now())?,
            Decision::Permit(_)
        ));
        Ok(())
    }

    #[test]
    fn friendly_duration_and_preset_equivalence() -> Result<()> {
        let parse = ReviewResponseDraftEditor::parse_span_text;
        assert!(parse("")?.is_none());
        assert_eq!(
            Duration::try_from(parse("5 minutes")?.unwrap())?,
            Duration::from_secs(300)
        );
        assert_eq!(ReviewResponseDraftEditor::duration_preset("60m"), Some(6));
        assert_eq!(ReviewResponseDraftEditor::duration_preset("PT5M"), Some(2));
        assert_eq!(ReviewResponseDraftEditor::duration_preset("PT17M"), None);
        assert!(parse("bad span").is_err());
        let mut form = Form::new(chat())?;
        form.frame(vec![]);
        form.click("This chat");
        form.replace("PT1H or empty for no expiry", "5 minutes");
        form.replace("PT30S or empty for default", "30 seconds");
        let log = Log::in_memory();
        form.submit()?.submit(&log, None)?;
        let Decision::Permit(grant) = log.inspect_at(&form.request, Timestamp::now())? else {
            panic!("Missing permit configured with friendly durations");
        };
        assert_eq!(
            Duration::try_from(grant.grant_timespan.unwrap())?,
            Duration::from_secs(300)
        );
        assert_eq!(grant.execution_timeout, Some(Duration::from_secs(30)));
        Ok(())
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
        form.click("Save denial rule");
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

    fn sample_piped_request(
        origin: ExecutionOrigin,
        scope_context: ScopeContext,
        arguments_json: &str,
        pipeline_input: cloud_terrastodon_execution::PipelineInputAuthorization,
    ) -> Result<Request> {
        use cloud_terrastodon_registry::Effect;
        use cloud_terrastodon_registry::TransitiveActionSubspaceSnapshot;
        let operation = "example::Speak".to_owned();
        Ok(Request {
            caller: None,
            argument_provenance: BTreeMap::new(),
            pipeline_input: Some(pipeline_input),
            resources: Vec::new(),
            subspace_snapshot: Some(TransitiveActionSubspaceSnapshot {
                operation: operation.clone(),
                subspace: "default".to_owned(),
                direct_effects: vec![Effect::Write],
                children: Vec::new(),
            }),
            operation,
            argument_shapes: Vec::new(),
            canonical_arguments: Some(CanonicalOperationArguments::from_json_str(arguments_json)?),
            presented_arguments: None,
            origin,
            scope_context,
            parent_permit: None,
        })
    }

    #[test]
    fn piped_bound_field_clears_pipeline_match_on_clear_all_and_authorizes_next_value() -> Result<()>
    {
        use cloud_terrastodon_execution::PipelineInputAuthorization;
        use facet_value::Value;
        let context = ScopeContext::default()
            .with_notebook_id("nb-1")
            .with_cell_id("cell-1")
            .with_new_cell_run("digest".into());
        let request = sample_piped_request(
            ExecutionOrigin::User,
            context,
            r#"{"text":"first"}"#,
            PipelineInputAuthorization {
                shape: "String".to_owned(),
                canonical_value: Some(Value::from("first")),
                value_digest: None,
                bound_field: Some("text".to_owned()),
                resource: None,
                provenance: ValueProvenance::new(),
            },
        )?;
        let mut form = Form::from_request(request)?;
        form.frame(vec![]);
        assert!(matches!(
            form.editor.permit.pipeline_match,
            Some(PipelineInputMatch::ExactValueDigest { .. })
        ));
        form.click("Review decision preview");
        assert!(form.shows("Pipeline input constraint: Exact value digest (String)"));

        form.click("Global (this origin)");
        assert!(matches!(
            form.editor.permit.pipeline_match,
            Some(PipelineInputMatch::ExactValueDigest { .. })
        ));
        form.click("Clear all (any)");
        assert_eq!(form.editor.permit.argument_match, Arguments::AnyArguments);
        assert_eq!(form.editor.permit.pipeline_match, None);
        assert!(form.shows("Pipeline input constraint: None (any pipeline input)"));

        // Switching back to One call fails closed to exact arguments and pinned pipeline input.
        form.click("One call");
        assert!(matches!(
            form.editor.permit.pipeline_match,
            Some(PipelineInputMatch::ExactValueDigest { .. })
        ));
        form.click("Global (this origin)");
        assert_eq!(form.editor.permit.argument_match, Arguments::AnyArguments);
        assert_eq!(form.editor.permit.pipeline_match, None);

        let log = Log::in_memory();
        form.submit()?.submit(&log, None)?;

        let mut second = form.request.clone();
        second.canonical_arguments = Some(CanonicalOperationArguments::from_json_str(
            r#"{"text":"completely different sentence"}"#,
        )?);
        second.pipeline_input = Some(PipelineInputAuthorization {
            shape: "String".to_owned(),
            canonical_value: Some(Value::from("completely different sentence")),
            value_digest: None,
            bound_field: Some("text".to_owned()),
            resource: None,
            provenance: ValueProvenance::new(),
        });
        assert!(matches!(
            log.inspect_at(&second, Timestamp::now())?,
            Decision::Permit(_)
        ));
        Ok(())
    }

    #[test]
    fn unbound_pipeline_input_checkbox_toggles_pin_and_warns_about_unowned_resources() -> Result<()>
    {
        use cloud_terrastodon_execution::CallerPrincipal;
        use cloud_terrastodon_execution::PipelineInputAuthorization;
        use cloud_terrastodon_execution::ResourceCapabilityRight;
        use cloud_terrastodon_execution::ResourceDescriptor;
        use cloud_terrastodon_execution::ResourceKind;
        let context = ScopeContext::default()
            .with_notebook_id("nb-1")
            .with_cell_id("cell-2")
            .with_new_cell_run("digest".into());
        let mut request = sample_piped_request(
            ExecutionOrigin::User,
            context,
            r#"{"text":"hello"}"#,
            PipelineInputAuthorization {
                shape: "LiveStreamHandle".to_owned(),
                canonical_value: None,
                value_digest: None,
                bound_field: None,
                resource: Some(ResourceDescriptor {
                    kind: ResourceKind::LiveStreamHandle,
                    id: "stream-1".to_owned(),
                    owner: CallerPrincipal::NotebookCell {
                        notebook_id: "nb-1".to_owned(),
                        cell_id: "cell-1".to_owned(),
                        origin: ExecutionOrigin::User,
                        chat_id: None,
                    },
                    live_handle_id: None,
                    generation: 0,
                    rights: vec![ResourceCapabilityRight::Read],
                    required_rights: vec![ResourceCapabilityRight::Read],
                    revoked: false,
                    label: None,
                }),
                provenance: ValueProvenance::new(),
            },
        )?;
        request.caller = Some(CallerPrincipal::NotebookCell {
            notebook_id: "nb-1".to_owned(),
            cell_id: "cell-2".to_owned(),
            origin: ExecutionOrigin::User,
            chat_id: None,
        });
        let mut form = Form::from_request(request)?;
        form.frame(vec![]);
        form.click("This notebook");

        let checkbox = "Pin pipeline input (LiveStreamHandle stream-1)";
        assert!(form.shows(checkbox));
        assert!(form.shows(
            "This permit also grants access to the reviewed resource(s): LiveStreamHandle stream-1. Other resources or streams will still require authorization."
        ));
        assert!(matches!(
            form.editor.permit.pipeline_match,
            Some(PipelineInputMatch::ResourceIdentity {
                kind: ResourceKind::LiveStreamHandle,
                ..
            })
        ));

        form.click(checkbox);
        assert_eq!(form.editor.permit.pipeline_match, None);
        form.click(checkbox);
        assert!(matches!(
            form.editor.permit.pipeline_match,
            Some(PipelineInputMatch::ResourceIdentity { .. })
        ));
        form.click("Clear all (any)");
        assert_eq!(form.editor.permit.pipeline_match, None);
        form.click("Match all (exact)");
        assert!(matches!(
            form.editor.permit.pipeline_match,
            Some(PipelineInputMatch::ResourceIdentity { .. })
        ));
        Ok(())
    }

    #[test]
    fn hidden_pipeline_input_never_clears_pipeline_match() -> Result<()> {
        use cloud_terrastodon_execution::PipelineInputAuthorization;
        use facet_value::Value;
        let hidden_request = sample_piped_request(
            ExecutionOrigin::Agent,
            chat(),
            r#"{"text":"secret"}"#,
            PipelineInputAuthorization {
                shape: "String".to_owned(),
                canonical_value: Some(Value::from("secret")),
                value_digest: None,
                bound_field: Some("text".to_owned()),
                resource: None,
                provenance: ValueProvenance::new().mark_hidden(),
            },
        )?;
        let mut form = Form::from_request(hidden_request)?;
        form.frame(vec![]);
        form.click("This chat");
        assert!(!form.shows("Clear all (any)"));
        assert!(matches!(
            form.editor.permit.pipeline_match,
            Some(PipelineInputMatch::ExactValueDigest { .. })
        ));
        // Even if a request begins visible, is cleared, and later gains hidden provenance,
        // pipeline_match must fail closed immediately.
        let visible_first = sample_piped_request(
            ExecutionOrigin::Agent,
            chat(),
            r#"{"text":"visible-first"}"#,
            PipelineInputAuthorization {
                shape: "String".to_owned(),
                canonical_value: Some(Value::from("visible-first")),
                value_digest: None,
                bound_field: None,
                resource: None,
                provenance: ValueProvenance::new(),
            },
        )?;
        let mut late_hidden = Form::from_request(visible_first)?;
        late_hidden.frame(vec![]);
        late_hidden.click("This chat");
        late_hidden.click("Clear all (any)");
        assert_eq!(late_hidden.editor.permit.pipeline_match, None);
        late_hidden
            .request
            .pipeline_input
            .as_mut()
            .unwrap()
            .provenance = ValueProvenance::new().mark_hidden();
        late_hidden.frame(vec![]);
        assert!(matches!(
            late_hidden.editor.permit.pipeline_match,
            Some(PipelineInputMatch::ExactValueDigest { .. })
        ));
        assert!(!late_hidden.shows("Pin pipeline input (Exact String digest)"));
        Ok(())
    }
}
