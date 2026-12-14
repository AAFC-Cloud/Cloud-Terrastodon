use super::agent_chat_command_view_mode::AgentChatCommandViewMode;
use super::agent_chat_permit_draft::AgentChatPermitDraft;
use super::agent_chat_pipeline_permission::AgentChatPipelinePermission;
use super::agent_chat_review_decision::AgentChatReviewDecision;
use super::agent_chat_rule_refinement::AgentChatRuleRefinement;
use super::agent_chat_stage_grant_draft::AgentChatStageGrantDraft;
use super::agent_chat_stage_promotion_draft::AgentChatStagePromotionDraft;
use super::agent_chat_terminal_style::AgentChatTerminalStyle;
use super::agent_chat_tool_result::AgentChatToolResult;
use super::agent_chat_transcript_action::AgentChatTranscriptAction;
use crate::capture_gui_failure::capture_gui_failure;
use crate::portal_tab_open::PortalTabOpen;
use crate::reflected_value_editor::ReflectedValueEditor;
use cloud_terrastodon_execution::OperationAuthorizationScope;
use cloud_terrastodon_execution::OperationAuthorizationScopeContext;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::TransitiveActionSubspaceSnapshot;
use cloud_terrastodon_shell::AgentApprovalRule;
use cloud_terrastodon_shell::AgentCommandRuleEvaluation;
use cloud_terrastodon_shell::AgentShellCommand;
use cloud_terrastodon_shell::AgentShellStage;
use cloud_terrastodon_shell::AgentShellStageEvaluation;
use eframe::egui::Align;
use eframe::egui::Button;
use eframe::egui::CollapsingHeader;
use eframe::egui::Color32;
use eframe::egui::ComboBox;
use eframe::egui::Label;
use eframe::egui::Layout;
use eframe::egui::RichText;
use eframe::egui::Stroke;
use eframe::egui::TextWrapMode;
use eframe::egui::Ui;
use eframe::egui::Vec2;
use eyre::Result;
use jiff::Timestamp;
use std::collections::BTreeMap;
use std::fmt::Write;
use teamy_cancellation::CancellationScope;
use teamy_tracing::DiagnosticReport;
use teamy_tracing::gui::escape_display;

/// A stage's parsed command, rule/log evaluation, and inline grant draft state.
pub(super) struct AgentChatPipelineStage {
    stage: AgentShellStage,
    evaluation: AgentCommandRuleEvaluation,
    grant_draft: AgentChatStageGrantDraft,
    promotion_draft: AgentChatStagePromotionDraft,
    presentation_choices: BTreeMap<String, usize>,
    decision: Option<AgentChatReviewDecision<Option<AgentChatPipelinePermission>>>,
    completed: bool,
    deferred_after_results: bool,
    rule_error: Option<DiagnosticReport>,
}

impl AgentChatPipelineStage {
    pub(super) fn new(
        AgentShellStageEvaluation { stage, evaluation }: AgentShellStageEvaluation,
        scope_context: &OperationAuthorizationScopeContext,
    ) -> Self {
        let has_canonical_arguments = stage.canonical_arguments.is_some();
        Self {
            stage,
            evaluation,
            grant_draft: AgentChatStageGrantDraft::default(),
            promotion_draft: AgentChatStagePromotionDraft::for_context(
                true,
                scope_context,
                has_canonical_arguments,
            ),
            presentation_choices: BTreeMap::new(),
            decision: None,
            completed: false,
            deferred_after_results: false,
            rule_error: None,
        }
    }

    pub(super) fn invocation(&self) -> &str {
        &self.stage.invocation
    }

    pub(super) fn has_args_snapshot(&self) -> bool {
        self.stage.args_snapshot.is_some()
    }

    pub(super) fn clear_deferred_after_results(&mut self) {
        self.deferred_after_results = false;
    }

    pub(super) fn apply_post_run_promotion(&mut self, permission: AgentChatPipelinePermission) {
        self.deferred_after_results = false;
        self.decision = Some(AgentChatReviewDecision::Approve(Some(permission)));
        self.rule_error = None;
    }

    pub(super) fn record_rule_error(&mut self, error: DiagnosticReport) {
        self.rule_error = Some(error);
    }

    pub(super) fn mark_completed(&mut self) {
        self.completed = self.stage.will_execute;
        self.stage.will_execute = false;
    }

    pub(super) fn needs_decision(&self) -> bool {
        self.stage.will_execute
            && self.evaluation.effective_rule == AgentApprovalRule::Ask
            && self.decision.is_none()
    }

    pub(super) fn denied_by_rule(&self) -> bool {
        self.stage.will_execute && self.evaluation.effective_rule == AgentApprovalRule::Deny
    }

    pub(super) fn denied_by_user(&self) -> bool {
        matches!(
            self.decision,
            Some(
                AgentChatReviewDecision::DenyAndContinue { .. }
                    | AgentChatReviewDecision::DenyAndStop { .. }
            )
        )
    }

    pub(super) fn allows_grant_customization(&self) -> bool {
        self.stage.rule_change.is_none() && !self.requires_interactive_approval()
    }

    pub(super) fn refinement_request(&self) -> AgentChatRuleRefinement {
        AgentChatRuleRefinement {
            command: self.stage.command.clone(),
            invocation: self.stage.invocation.clone(),
        }
    }

    /// Render this stage's grant draft rows inside an already-open two-column grid.
    pub(super) fn show_grant_draft_rows(
        &mut self,
        ui: &mut Ui,
        stage_index: usize,
        offer_scoped_permits: bool,
        scope_context: &OperationAuthorizationScopeContext,
    ) {
        let effects = self.stage.subspace_snapshot().transitive_effects();
        ui.weak("Effects");
        ui.label(format_effects(&effects)).on_hover_text("A permit covers this operation and its listed child operations. New effects or children require a fresh permit. Permanent rules are evaluated separately.");
        ui.end_row();
        let allow_customization = self.allows_grant_customization();
        let has_canonical_arguments = self.stage.canonical_arguments.is_some();
        self.grant_draft.normalize_for_context(
            allow_customization,
            offer_scoped_permits,
            scope_context,
            has_canonical_arguments,
        );
        if !allow_customization {
            ui.weak("Grant");
            ui.label("Once")
                .on_hover_text("Confirmation is required for each run of this command.");
            ui.end_row();
            return;
        }
        let mut editor = AgentChatPermitDraft::configure_editor(
            ReflectedValueEditor::new().with_id_salt(("stage-grant", stage_index)),
            scope_context,
            self.stage.canonical_arguments.as_ref(),
        )
        .with_enum_options::<AgentChatStageGrantDraft>(
            Some(Box::new(move |index, _| {
                offer_scoped_permits || index != AgentChatStageGrantDraft::VARIANT_SCOPED_PERMIT
            })),
            None,
            Some(Box::new(|index, variant| {
                AgentChatStageGrantDraft::label_for_variant_index(index)
                    .map_or_else(|| variant.effective_name().to_owned(), str::to_owned)
            })),
        );
        if editor.show_grid_rows(ui, "Grant", &mut self.grant_draft) {
            self.grant_draft.normalize_for_context(
                allow_customization,
                offer_scoped_permits,
                scope_context,
                has_canonical_arguments,
            );
            self.rule_error = None;
        }
    }

    /// Validate and build this stage's drafted permit/rule without committing it yet.
    pub(super) fn preview_submit_permit(
        &mut self,
        offer_scoped_permits: bool,
        scope_context: &OperationAuthorizationScopeContext,
        now: Timestamp,
    ) -> Result<(Option<AgentChatPipelinePermission>, bool)> {
        let allow_customization = self.allows_grant_customization();
        self.grant_draft.normalize_for_context(
            allow_customization,
            offer_scoped_permits,
            scope_context,
            self.stage.canonical_arguments.is_some(),
        );
        match self.grant_draft.resolve_permission(
            &self.stage,
            allow_customization,
            scope_context,
            now,
        ) {
            Ok(outcome) => {
                self.rule_error = None;
                Ok(outcome)
            }
            Err(error) => {
                let message = format!("{error:#}");
                self.rule_error = Some(capture_gui_failure(error, "Could not create a permit"));
                Err(eyre::eyre!(message))
            }
        }
    }

    pub(super) fn commit_permit(
        &mut self,
        permission: Option<AgentChatPipelinePermission>,
        deferred_after_results: bool,
    ) {
        self.decision = Some(AgentChatReviewDecision::Approve(permission));
        self.deferred_after_results = deferred_after_results;
        self.rule_error = None;
    }

    pub(super) fn commit_denial(
        &mut self,
        denial: AgentChatReviewDecision<Option<AgentChatPipelinePermission>>,
    ) {
        self.decision = Some(denial);
        self.deferred_after_results = false;
        self.rule_error = None;
    }

    pub(super) fn status(
        &self,
        saved: bool,
        permits_recorded: bool,
        cancelled: bool,
        pipeline_denied: bool,
    ) -> &'static str {
        if self.completed {
            return "Already executed";
        }
        if !self.stage.will_execute {
            return "Skipped · type inspection";
        }
        match self.decision {
            Some(_) if self.denied_by_rule() => "Denied by rule",
            Some(AgentChatReviewDecision::Approve(None)) if self.deferred_after_results => {
                "Permitted once · decide after results"
            }
            Some(AgentChatReviewDecision::Approve(None)) => "Approved",
            Some(AgentChatReviewDecision::Approve(Some(
                AgentChatPipelinePermission::RecordPermit(ref permit),
            ))) if self.deferred_after_results
                && matches!(permit.scope, OperationAuthorizationScope::ToolCall(_)) =>
            {
                "Permitted once · decide after results"
            }
            Some(AgentChatReviewDecision::Approve(Some(
                AgentChatPipelinePermission::RecordPermit(_),
            ))) if permits_recorded => "Permit recorded",
            Some(AgentChatReviewDecision::Approve(Some(
                AgentChatPipelinePermission::RecordPermit(_),
            ))) if cancelled || pipeline_denied => "Permit discarded",
            Some(AgentChatReviewDecision::Approve(Some(
                AgentChatPipelinePermission::RecordPermit(_),
            ))) => "Permit requested",
            Some(AgentChatReviewDecision::Approve(Some(
                AgentChatPipelinePermission::SaveRule(_),
            ))) if saved => "Permit rule saved",
            Some(AgentChatReviewDecision::Approve(Some(
                AgentChatPipelinePermission::SaveRule(_),
            ))) if cancelled => "Permit rule cancelled",
            Some(AgentChatReviewDecision::Approve(Some(
                AgentChatPipelinePermission::SaveRule(_),
            ))) if pipeline_denied => "Permit rule discarded",
            Some(AgentChatReviewDecision::Approve(Some(
                AgentChatPipelinePermission::SaveRule(_),
            ))) => "Permit rule requested",
            Some(AgentChatReviewDecision::DenyAndContinue { .. }) => "Denied · continued",
            Some(AgentChatReviewDecision::DenyAndStop { .. }) => "Denied · reply stopped",
            None => match self.evaluation.effective_rule {
                AgentApprovalRule::Allow if self.evaluation.matched_permit.is_some() => {
                    "Permitted by active grant"
                }
                AgentApprovalRule::Allow => "Permitted always",
                AgentApprovalRule::Deny => "Denied by rule",
                AgentApprovalRule::Ask if cancelled => "Cancelled",
                AgentApprovalRule::Ask if pipeline_denied => "Blocked",
                AgentApprovalRule::Ask if self.evaluation.stale_permit.is_some() => {
                    "Ask · definition changed"
                }
                AgentApprovalRule::Ask if self.stage.rule_change.is_some() => {
                    "Rule change · approval required"
                }
                AgentApprovalRule::Ask if self.requires_interactive_approval() => {
                    "Confirmation required for each run"
                }
                AgentApprovalRule::Ask
                    if self.evaluation.configured_rule == AgentApprovalRule::Allow =>
                {
                    "Ask · forced review"
                }
                AgentApprovalRule::Ask => "Ask always",
            },
        }
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "Explicit stage rendering parameters avoid introducing a parameter bag."
    )]
    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        stage_index: usize,
        pending: bool,
        can_promote_after_run: bool,
        offer_scoped_permits: bool,
        scope_context: &OperationAuthorizationScopeContext,
        status: &str,
        view_mode: AgentChatCommandViewMode,
        scope: &CancellationScope,
        navigation: &mut Option<PortalTabOpen>,
    ) -> Option<AgentChatTranscriptAction> {
        let can_decide = pending && self.needs_decision();
        let preview_format = view_mode
            .preview_format()
            .filter(|_| self.stage.args_snapshot.is_some());
        let row_height =
            AgentChatTerminalStyle::command_line_height(ui).max(ui.spacing().interact_size.y);
        ui.allocate_ui_with_layout(
            Vec2::new(ui.available_width(), row_height),
            Layout::right_to_left(Align::Center),
            |ui| {
                self.show_status(ui, status, can_decide);
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    if preview_format.is_some() {
                        let short_name = self
                            .stage
                            .operation_name
                            .rsplit("::")
                            .next()
                            .unwrap_or(&self.stage.operation_name);
                        let label = if stage_index != 0 {
                            format!("| {short_name}")
                        } else {
                            short_name.to_owned()
                        };
                        ui.label(RichText::new(escape_display(&label)).monospace().strong())
                            .on_hover_text(escape_display(&self.stage.operation_name));
                    } else if stage_index != 0 {
                        let command = format!("| {}", self.invocation());
                        AgentChatTerminalStyle::show_command_line(ui, &command);
                    } else {
                        AgentChatTerminalStyle::show_command(ui, self.invocation());
                    }
                });
            },
        );
        if let (Some(format), Some(snapshot)) = (preview_format, &self.stage.args_snapshot) {
            AgentChatToolResult::show_cli_output_in_format(
                ui,
                snapshot.output(),
                ui.make_persistent_id(("stage-args", stage_index)),
                format,
                None,
                scope,
                false,
                navigation,
            );
        }
        if let Some(rule) = &self.stage.rule_change {
            ui.label(escape_display(&format!("Propose rule · {}", rule.as_str())));
        }
        if let Some(stale) = &self.evaluation.stale_permit {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                escape_display(&stale.format_notice()),
            );
        } else if let Some(granted_at) = self.evaluation.last_granted_at
            && self.needs_decision()
        {
            ui.weak(format!(
                "You permitted this {}",
                AgentChatPermitDraft::format_relative_elapsed(granted_at, Timestamp::now())
            ));
        }
        if can_decide {
            self.show_presented_arguments(ui);
            self.show_subspace_tree(ui);
        } else {
            self.show_presented_argument_summary(ui);
        }
        let mut action = None;
        if can_promote_after_run && self.can_promote_after_run() {
            action =
                self.show_post_run_promotion(ui, stage_index, offer_scoped_permits, scope_context);
        }
        if let Some(error) = &self.rule_error {
            ui.colored_label(ui.visuals().error_fg_color, format!("{:#}", error.report));
        }
        if let Some(identity) = &self.stage.resolved_scope {
            ui.weak(escape_display(&identity.to_string()));
        }
        for note in &self.stage.notes {
            ui.weak(note);
        }
        if let Some(reason) = &self.evaluation.decision_reason {
            ui.weak(escape_display(reason));
        }
        if let Some(permit) = &self.evaluation.matched_permit
            && self.evaluation.effective_rule == AgentApprovalRule::Allow
        {
            ui.weak(escape_display(&format_permit_summary(
                permit,
                self.evaluation.matched_permit_uses,
            )));
        }
        if let Some(AgentChatReviewDecision::Approve(Some(permission))) = &self.decision {
            match permission {
                AgentChatPipelinePermission::SaveRule(rule) => {
                    ui.weak(escape_display(rule.as_str()));
                }
                AgentChatPipelinePermission::RecordPermit(permit) => {
                    ui.weak(escape_display(&format_permit_summary(permit, None)));
                }
            }
        }
        if let Some(reason) = self
            .decision
            .as_ref()
            .and_then(AgentChatReviewDecision::deny_reason)
        {
            ui.weak(escape_display(&format!("Deny reason · {reason}")));
        }
        if !self.evaluation.matched_rule_ids.is_empty() {
            CollapsingHeader::new(format!(
                "{} matching rule(s)",
                self.evaluation.matched_rule_ids.len(),
            ))
            .show(ui, |ui| {
                for rule_id in &self.evaluation.matched_rule_ids {
                    ui.horizontal_wrapped(|ui| {
                        ui.strong("Matched");
                        ui.label(escape_display(rule_id));
                    });
                }
            });
        }
        action
    }

    pub(super) fn write_rules(&self, transcript: &mut String) {
        if let Some(identity) = &self.stage.resolved_scope {
            let _ = writeln!(transcript, "  {identity}");
        }
        if let Some(stale) = &self.evaluation.stale_permit {
            let _ = writeln!(transcript, "  Drift · {}", stale.format_notice());
        }
        for rule_id in &self.evaluation.matched_rule_ids {
            let _ = writeln!(transcript, "  Matched · {rule_id}");
        }
        if let Some(reason) = &self.evaluation.decision_reason {
            let _ = writeln!(transcript, "  Reason · {reason}");
        }
        if let Some(AgentChatReviewDecision::Approve(Some(permission))) = &self.decision {
            match permission {
                AgentChatPipelinePermission::SaveRule(rule) => {
                    let _ = writeln!(transcript, "  Chosen rule · {}", rule.as_str());
                }
                AgentChatPipelinePermission::RecordPermit(permit) => {
                    let _ = writeln!(
                        transcript,
                        "  Chosen permit · {}",
                        format_permit_summary(permit, None)
                    );
                }
            }
        }
        if let Some(reason) = self
            .decision
            .as_ref()
            .and_then(AgentChatReviewDecision::deny_reason)
        {
            let _ = writeln!(transcript, "  Deny reason · {reason}");
        }
    }

    fn show_presented_arguments(&mut self, ui: &mut Ui) {
        let Some(presented) = &self.stage.presented_arguments else {
            return;
        };
        if presented.slots.is_empty() {
            return;
        }
        ui.horizontal_wrapped(|ui| {
            for (slot_index, slot) in presented.slots.iter().enumerate() {
                let slot_key = slot.path.join(".");
                let label = if slot_key.is_empty() {
                    "argument".to_owned()
                } else {
                    slot_key.clone()
                };
                ui.weak(format!("{label}:"));
                if slot.choices.len() > 1 {
                    let selected = self
                        .presentation_choices
                        .entry(slot_key.clone())
                        .or_insert(0);
                    if *selected >= slot.choices.len() {
                        *selected = 0;
                    }
                    let current = &slot.choices[*selected];
                    ComboBox::from_id_salt(("arg-presentation", slot_index, &slot_key))
                        .selected_text(escape_display(&current.label))
                        .show_ui(ui, |ui| {
                            for (choice_index, choice) in slot.choices.iter().enumerate() {
                                let suffix = if choice.is_canonical {
                                    " (canonical)"
                                } else {
                                    " (alias)"
                                };
                                ui.selectable_value(
                                    selected,
                                    choice_index,
                                    escape_display(&format!("{}{}", choice.label, suffix)),
                                );
                            }
                        })
                        .response
                        .on_hover_text(escape_display(&format!(
                            "Canonical value: {}",
                            slot.canonical_value
                        )));
                } else {
                    ui.label(RichText::new(escape_display(&slot.display)).monospace())
                        .on_hover_text(escape_display(&format!(
                            "Canonical value: {}",
                            slot.canonical_value
                        )));
                }
                if let Some(note) = &slot.unresolved_note {
                    ui.colored_label(ui.visuals().warn_fg_color, escape_display(note));
                }
            }
        });
    }

    fn show_presented_argument_summary(&self, ui: &mut Ui) {
        let Some(presented) = &self.stage.presented_arguments else {
            return;
        };
        let notable: Vec<_> = presented
            .slots
            .iter()
            .filter(|slot| slot.display != slot.canonical_value || slot.unresolved_note.is_some())
            .collect();
        if notable.is_empty() {
            return;
        }
        ui.horizontal_wrapped(|ui| {
            for slot in notable {
                let slot_key = slot.path.join(".");
                let label = if slot_key.is_empty() {
                    "argument".to_owned()
                } else {
                    slot_key
                };
                ui.weak(format!("{label}:"));
                ui.label(RichText::new(escape_display(&slot.display)).monospace())
                    .on_hover_text(escape_display(&format!(
                        "Canonical value: {}",
                        slot.canonical_value
                    )));
                if let Some(note) = &slot.unresolved_note {
                    ui.colored_label(ui.visuals().warn_fg_color, escape_display(note));
                }
            }
        });
    }

    fn show_subspace_tree(&self, ui: &mut Ui) {
        let snapshot = self.stage.subspace_snapshot();
        let transitive_effects = snapshot.transitive_effects();
        if transitive_effects.is_empty() && snapshot.children.is_empty() {
            return;
        }
        let header = format!(
            "Action subspace · {} ({})",
            snapshot.subspace,
            format_effects(&transitive_effects)
        );
        CollapsingHeader::new(header)
            .id_salt(("subspace-tree", &self.stage.operation_name))
            .default_open(!snapshot.children.is_empty())
            .show(ui, |ui| {
                show_subspace_node(ui, &snapshot, 0);
            });
    }

    fn can_promote_after_run(&self) -> bool {
        if !self.stage.will_execute
            || !self.allows_grant_customization()
            || self.evaluation.effective_rule != AgentApprovalRule::Ask
            || self.deferred_after_results
        {
            return false;
        }
        match &self.decision {
            Some(AgentChatReviewDecision::Approve(None)) => true,
            Some(AgentChatReviewDecision::Approve(Some(
                AgentChatPipelinePermission::RecordPermit(permit),
            ))) => matches!(permit.scope, OperationAuthorizationScope::ToolCall(_)),
            _ => false,
        }
    }

    fn show_post_run_promotion(
        &mut self,
        ui: &mut Ui,
        stage_index: usize,
        offer_scoped_permits: bool,
        scope_context: &OperationAuthorizationScopeContext,
    ) -> Option<AgentChatTranscriptAction> {
        let mut action = None;
        let has_canonical_arguments = self.stage.canonical_arguments.is_some();
        CollapsingHeader::new("Grant permit…")
            .id_salt(("post-run-permit", stage_index, &self.stage.operation_name))
            .default_open(false)
            .show(ui, |ui| {
                self.promotion_draft.normalize_for_context(
                    offer_scoped_permits,
                    scope_context,
                    has_canonical_arguments,
                );
                let mut editor = AgentChatPermitDraft::configure_editor(
                    ReflectedValueEditor::new(),
                    scope_context,
                    self.stage.canonical_arguments.as_ref(),
                )
                .with_enum_options::<AgentChatStagePromotionDraft>(
                    Some(Box::new(move |index, _| {
                        offer_scoped_permits
                            || index != AgentChatStagePromotionDraft::VARIANT_SCOPED_PERMIT
                    })),
                    None,
                    None,
                );
                if editor.show_grid(
                    ui,
                    (
                        "post-run-promotion-grid",
                        stage_index,
                        &self.stage.operation_name,
                    ),
                    "Grant",
                    &mut self.promotion_draft,
                ) {
                    self.promotion_draft.normalize_for_context(
                        offer_scoped_permits,
                        scope_context,
                        has_canonical_arguments,
                    );
                    self.rule_error = None;
                }
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    let submit = ui
                        .add(
                            Button::new(RichText::new("Submit").strong().color(Color32::WHITE))
                                .fill(Color32::from_rgb(0, 103, 184))
                                .stroke(Stroke::NONE)
                                .corner_radius(6)
                                .min_size(Vec2::new(72.0, 26.0)),
                        )
                        .clicked();
                    if submit {
                        match self.promotion_draft.build_permission(
                            &self.stage,
                            scope_context,
                            Timestamp::now(),
                        ) {
                            Ok(permission) => {
                                action = Some(AgentChatTranscriptAction::Promote {
                                    stage_index,
                                    permission,
                                });
                                self.rule_error = None;
                            }
                            Err(error) => {
                                self.rule_error = Some(capture_gui_failure(
                                    error,
                                    "Could not create a future permission",
                                ));
                            }
                        }
                    }
                    if ui
                        .add(
                            Button::new("Refine permissions in new chat")
                                .frame_when_inactive(false),
                        )
                        .clicked()
                    {
                        action = Some(AgentChatTranscriptAction::Refine(self.refinement_request()));
                    }
                });
            });
        action
    }

    fn show_status(&self, ui: &mut Ui, status: &str, pending: bool) {
        let color = if self.denied_by_rule() || self.denied_by_user() {
            ui.visuals().error_fg_color
        } else if pending {
            ui.visuals().warn_fg_color
        } else {
            ui.visuals().weak_text_color()
        };
        ui.label(RichText::new(status).color(color));
    }

    fn requires_interactive_approval(&self) -> bool {
        AgentShellCommand::resolve(&self.stage.command)
            .is_ok_and(AgentShellCommand::requires_interactive_approval)
    }
}

fn show_subspace_node(ui: &mut Ui, node: &TransitiveActionSubspaceSnapshot, depth: usize) {
    let short_name = node
        .operation
        .rsplit("::")
        .next()
        .unwrap_or(node.operation.as_str());
    let effects = format_effects(&node.direct_effects);
    let prefix = if depth == 0 { "" } else { "→ " };
    let indent = depth as f32 * 14.0;
    ui.horizontal_wrapped(|ui| {
        if indent > 0.0 {
            ui.add_space(indent);
        }
        ui.label(RichText::new(format!("{prefix}{short_name}")).monospace())
            .on_hover_text(escape_display(&node.operation));
        ui.add(
            Label::new(RichText::new(format!("{} · {effects}", node.subspace)).weak())
                .wrap_mode(TextWrapMode::Extend),
        );
    });
    for child in &node.children {
        show_subspace_node(ui, child, depth + 1);
    }
}

fn format_effects(effects: &[Effect]) -> String {
    if effects.is_empty() {
        return "pure".to_owned();
    }
    effects
        .iter()
        .map(|effect| format!("{effect:?}"))
        .collect::<Vec<_>>()
        .join(", ")
}

fn format_permit_summary(
    permit: &cloud_terrastodon_execution::OperationAuthorizationPermitDetails,
    uses: Option<u64>,
) -> String {
    let scope = permit.scope.tier_label();
    let mut parts = vec![scope.to_owned()];
    if let Some(limit) = permit.max_uses {
        if let Some(used) = uses {
            parts.push(format!("{used}/{limit} used"));
        } else {
            parts.push(format!("max {limit} use(s)"));
        }
    }
    if let Some(timeout) = permit.execution_timeout {
        parts.push(format!("timeout {}s", timeout.as_secs()));
    }
    if let Ok(Some(expiry)) = permit.expires_at() {
        parts.push(format!("until {}", expiry.strftime("%Y-%m-%d %H:%M UTC")));
    }
    parts.join(" · ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_execution::ArgumentPresentationChoice;
    use cloud_terrastodon_execution::OperationAuthorizationStalePermit;
    use cloud_terrastodon_execution::PresentedArgumentSlot;
    use cloud_terrastodon_execution::PresentedOperationArguments;
    use cloud_terrastodon_shell::AgentApprovalPolicy;
    use cloud_terrastodon_shell::CloudTerrastodonShellExpression;
    use eframe::egui::Context;
    use eframe::egui::Grid;
    use eframe::egui::Pos2;
    use eframe::egui::RawInput;
    use eframe::egui::Rect;
    use eframe::egui::Shape;
    use eyre::Result;

    fn collect_shape_texts(shape: &Shape, out: &mut Vec<String>) {
        match shape {
            Shape::Text(text) => out.push(text.galley.text().to_owned()),
            Shape::Vec(shapes) => {
                for nested in shapes {
                    collect_shape_texts(nested, out);
                }
            }
            _ => {}
        }
    }

    #[test]
    fn a_short_approved_command_uses_one_row_in_a_tall_transcript() -> Result<()> {
        let evaluation = "echo hello"
            .parse::<CloudTerrastodonShellExpression>()?
            .approval_evaluations(&AgentApprovalPolicy::default())?
            .remove(0);
        let scope_context = OperationAuthorizationScopeContext::default();
        let mut stage = AgentChatPipelineStage::new(evaluation, &scope_context);
        let output = Context::default().run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(720.0, 480.0))),
                ..Default::default()
            },
            |ui| {
                let status = stage.status(false, false, false, false);
                let top = ui.cursor().min.y;
                teamy_cancellation::CancellationToken::new()
                    .with_scope(|scope| {
                        stage.show(
                            ui,
                            0,
                            false,
                            false,
                            false,
                            &scope_context,
                            status,
                            AgentChatCommandViewMode::Cli,
                            &scope,
                            &mut None,
                        );
                        eyre::Ok(())
                    })
                    .unwrap();
                let consumed_height = ui.cursor().min.y - top;
                assert!(
                    (0.0..64.0).contains(&consumed_height),
                    "approval row height {consumed_height}"
                );
            },
        );
        output.drop_without_applying_deltas();
        Ok(())
    }

    #[test]
    fn renders_presented_argument_dropdowns_subspace_tree_and_drift_banner() -> Result<()> {
        let mut evaluation = "az rg list --account personal --tenant personal"
            .parse::<CloudTerrastodonShellExpression>()?
            .approval_evaluations(&AgentApprovalPolicy::default())?
            .remove(0);
        evaluation.stage.presented_arguments = Some(PresentedOperationArguments {
            slots: vec![
                PresentedArgumentSlot {
                    path: vec!["tenant".to_owned()],
                    display: "personal".to_owned(),
                    canonical_value: "00000000-0000-0000-0000-000000000001".to_owned(),
                    choices: vec![
                        ArgumentPresentationChoice {
                            label: "personal".to_owned(),
                            value: "personal".to_owned(),
                            is_canonical: false,
                        },
                        ArgumentPresentationChoice {
                            label: "00000000-0000-0000-0000-000000000001".to_owned(),
                            value: "00000000-0000-0000-0000-000000000001".to_owned(),
                            is_canonical: true,
                        },
                    ],
                    unresolved_note: None,
                },
                PresentedArgumentSlot {
                    path: vec!["account".to_owned()],
                    display: "work".to_owned(),
                    canonical_value: "00000000-0000-0000-0000-000000000002".to_owned(),
                    choices: vec![
                        ArgumentPresentationChoice {
                            label: "work".to_owned(),
                            value: "work".to_owned(),
                            is_canonical: false,
                        },
                        ArgumentPresentationChoice {
                            label: "00000000-0000-0000-0000-000000000002".to_owned(),
                            value: "00000000-0000-0000-0000-000000000002".to_owned(),
                            is_canonical: true,
                        },
                    ],
                    unresolved_note: None,
                },
            ],
        });
        evaluation.evaluation.stale_permit = Some(OperationAuthorizationStalePermit {
            permit_id:
                cloud_terrastodon_execution::OperationAuthorizationPermitDetails::new_permit_id(),
            granted_at: Timestamp::UNIX_EPOCH,
            drift_diagnostic: "child operation added Write effect".to_owned(),
        });

        let scope_context = OperationAuthorizationScopeContext::default()
            .with_thread_id("thread-1")
            .with_turn_id("turn-1")
            .with_tool_call_id("call-1");
        let mut stage = AgentChatPipelineStage::new(evaluation, &scope_context);
        let context = Context::default();
        context.enable_accesskit();
        let mut output = context.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 600.0))),
                ..Default::default()
            },
            |ui| {
                let status = stage.status(false, false, false, false);
                teamy_cancellation::CancellationToken::new()
                    .with_scope(|scope| {
                        stage.show(
                            ui,
                            0,
                            true,
                            false,
                            true,
                            &scope_context,
                            status,
                            AgentChatCommandViewMode::Cli,
                            &scope,
                            &mut None,
                        );
                        Grid::new("stage-grant-test").num_columns(2).show(ui, |ui| {
                            stage.show_grant_draft_rows(ui, 0, true, &scope_context);
                        });
                        eyre::Ok(())
                    })
                    .unwrap();
            },
        );
        output.textures_delta.clear();
        let tree = output.platform_output.accesskit_update.as_ref().unwrap();
        let labels: Vec<&str> = tree
            .nodes
            .iter()
            .filter_map(|(_, node)| node.label())
            .collect();
        let mut rendered_texts = Vec::new();
        for clipped in &output.shapes {
            collect_shape_texts(&clipped.shape, &mut rendered_texts);
        }
        assert!(
            rendered_texts.iter().any(|text| {
                text.contains("Operation definition changed since you permitted this on")
            }),
            "expected drift banner in rendered text: {rendered_texts:?}"
        );
        assert!(
            labels
                .iter()
                .any(|label| label.contains("Action subspace · default (Read)")),
            "expected transitive action subspace header in labels: {labels:?}"
        );
        assert!(
            rendered_texts
                .iter()
                .any(|text| text.contains("AzureResourceGroupListRequest")),
            "expected child operation in rendered subspace tree: {rendered_texts:?}"
        );
        assert!(
            tree.nodes
                .iter()
                .any(|(_, node)| node.value() == Some("Once") || node.label() == Some("Once")),
            "expected typed Grant selector defaulting to Once in tree nodes"
        );
        assert!(
            rendered_texts.iter().any(|text| text == "personal"),
            "expected tenant alias presentation dropdown in rendered text: {rendered_texts:?}"
        );
        assert!(
            rendered_texts.iter().any(|text| text == "work"),
            "expected account alias presentation dropdown in rendered text: {rendered_texts:?}"
        );
        Ok(())
    }

    #[test]
    fn cli_view_prefixes_first_stage_with_prompt_and_later_stages_with_pipe() -> Result<()> {
        let mut evaluations = "account list | select id"
            .parse::<CloudTerrastodonShellExpression>()?
            .approval_evaluations(&AgentApprovalPolicy::default())?;
        let scope_context = OperationAuthorizationScopeContext::default();
        let mut stages: Vec<_> = evaluations
            .drain(..)
            .map(|evaluation| AgentChatPipelineStage::new(evaluation, &scope_context))
            .collect();
        let mut output = Context::default().run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(720.0, 480.0))),
                ..Default::default()
            },
            |ui| {
                teamy_cancellation::CancellationToken::new()
                    .with_scope(|scope| {
                        for (stage_index, stage) in stages.iter_mut().enumerate() {
                            let status = stage.status(false, false, false, false);
                            stage.show(
                                ui,
                                stage_index,
                                false,
                                false,
                                false,
                                &scope_context,
                                status,
                                AgentChatCommandViewMode::Cli,
                                &scope,
                                &mut None,
                            );
                        }
                        eyre::Ok(())
                    })
                    .unwrap();
            },
        );
        output.textures_delta.clear();
        let mut rendered_texts = Vec::new();
        for clipped in &output.shapes {
            collect_shape_texts(&clipped.shape, &mut rendered_texts);
        }
        assert!(
            rendered_texts.iter().any(|text| text == "$ account list"),
            "first pipeline stage should use `$ ` prefix: {rendered_texts:?}"
        );
        assert!(
            rendered_texts.iter().any(|text| text == "| select id"),
            "subsequent pipeline stages should use `| ` prefix: {rendered_texts:?}"
        );
        assert!(
            !rendered_texts.iter().any(|text| text == "  account list"),
            "first pipeline stage should not use leading spaces: {rendered_texts:?}"
        );
        Ok(())
    }

    #[test]
    fn command_stage_can_render_args_struct_in_tree_and_facet_pretty_views() -> Result<()> {
        let evaluation = "account login azure 11111111-1111-4111-8111-111111111111 --source azure-cli --reauthenticate"
            .parse::<CloudTerrastodonShellExpression>()?
            .approval_evaluations(&AgentApprovalPolicy::default())?
            .remove(0);
        assert!(
            evaluation.stage.args_snapshot.is_some(),
            "parsed account login azure stage should capture its command args snapshot"
        );
        let scope_context = OperationAuthorizationScopeContext::default();
        let mut stage = AgentChatPipelineStage::new(evaluation, &scope_context);
        let context = Context::default();

        for (mode, expected_snippet) in [
            (AgentChatCommandViewMode::Tree, "AccountLoginAzureArgs"),
            (AgentChatCommandViewMode::Tree, "reauthenticate"),
            (
                AgentChatCommandViewMode::FacetPretty,
                "AccountLoginAzureArgs",
            ),
            (
                AgentChatCommandViewMode::FacetPretty,
                "reauthenticate: true",
            ),
            (AgentChatCommandViewMode::Json, "\"reauthenticate\": true"),
        ] {
            let mut output = context.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 600.0))),
                    ..Default::default()
                },
                |ui| {
                    let status = stage.status(false, false, false, false);
                    teamy_cancellation::CancellationToken::new()
                        .with_scope(|scope| {
                            stage.show(
                                ui,
                                0,
                                true,
                                false,
                                false,
                                &scope_context,
                                status,
                                mode,
                                &scope,
                                &mut None,
                            );
                            eyre::Ok(())
                        })
                        .unwrap();
                },
            );
            output.textures_delta.clear();
            let mut rendered_texts = Vec::new();
            for clipped in &output.shapes {
                collect_shape_texts(&clipped.shape, &mut rendered_texts);
            }
            assert!(
                rendered_texts
                    .iter()
                    .any(|text| text.contains(expected_snippet)),
                "expected {expected_snippet:?} in {mode:?} view: {rendered_texts:?}"
            );
        }
        Ok(())
    }

    #[test]
    fn post_run_promotion_uses_typed_grant_builder_and_single_submit() -> Result<()> {
        use eframe::egui::Event;
        use eframe::egui::accesskit::Action;
        use eframe::egui::accesskit::ActionRequest;
        use eframe::egui::accesskit::TreeId;

        let evaluation = "az resource-group list --account personal --tenant personal"
            .parse::<CloudTerrastodonShellExpression>()?
            .approval_evaluations(&AgentApprovalPolicy::default())?
            .remove(0);
        let scope_context = OperationAuthorizationScopeContext::default()
            .with_thread_id("thread-promote")
            .with_turn_id("turn-1")
            .with_tool_call_id("call-1");
        let mut stage = AgentChatPipelineStage::new(evaluation, &scope_context);
        stage.commit_permit(None, false);

        let context = Context::default();
        context.enable_accesskit();
        let draw = |stage: &mut AgentChatPipelineStage, events| {
            let mut action = None;
            let mut frame = context.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(720.0, 480.0))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    let status = stage.status(false, false, false, false);
                    teamy_cancellation::CancellationToken::new()
                        .with_scope(|scope| {
                            action = stage.show(
                                ui,
                                0,
                                false,
                                true,
                                true,
                                &scope_context,
                                status,
                                AgentChatCommandViewMode::Cli,
                                &scope,
                                &mut None,
                            );
                            eyre::Ok(())
                        })
                        .unwrap();
                },
            );
            frame.textures_delta.clear();
            (frame, action)
        };
        let click = |stage: &mut AgentChatPipelineStage, label: &str| {
            let (frame, _) = draw(stage, Vec::new());
            let tree = frame.platform_output.accesskit_update.unwrap();
            let (target, _) = tree
                .nodes
                .iter()
                .find(|(_, node)| node.label() == Some(label) || node.value() == Some(label))
                .unwrap_or_else(|| panic!("expected post-run control {label:?}"));
            draw(
                stage,
                vec![Event::AccessKitActionRequest(ActionRequest {
                    action: Action::Click,
                    target_tree: TreeId::ROOT,
                    target_node: *target,
                    data: None,
                })],
            )
            .1
        };

        assert!(click(&mut stage, "Grant permit…").is_none());
        assert!(click(&mut stage, "Scoped permit").is_none());
        assert!(click(&mut stage, "Permanent rule").is_none());
        assert!(click(&mut stage, "Equivalent arguments").is_none());
        assert!(click(&mut stage, "Any arguments").is_none());
        let Some(AgentChatTranscriptAction::Promote {
            stage_index: 0,
            permission: AgentChatPipelinePermission::SaveRule(rule),
        }) = click(&mut stage, "Submit")
        else {
            panic!("expected SaveRule promotion after clicking Submit");
        };
        assert!(rule.as_str().contains("AzureResourceGroupListArgs"));
        assert!(!rule.as_str().contains("--equivalent-args"));
        Ok(())
    }
}
