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
use eframe::egui::Ui;
use eyre::Result;
use eyre::bail;

/// Both forms survive changes of the active review decision.
pub(crate) struct ReviewResponseDraftEditor {
    pub permit: PermitResponseDraft,
    pub deny: DenyResponseDraft,
    pub is_permit: bool,
    timespan: String,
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
        Ok(Self {
            deny: DenyResponseDraft {
                reason: String::new(),
                scope: permit.scope.clone(),
                continuation: DenyContinuationMode::Continue,
            },
            permit,
            is_permit: true,
            timespan: String::new(),
            save_denial: false,
            match_fields: vec![],
            permit_fields: vec![],
            all_commands: false,
        })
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
        fields: std::collections::BTreeMap<String, String>,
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
        } else if fields.is_empty() {
            ui.weak("No visible arguments are available for a saved rule.");
        }
        Ok(())
    }

    pub fn show(&mut self, ui: &mut Ui, request: &Request, force: bool) -> bool {
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.is_permit, true, "Permit");
            ui.selectable_value(&mut self.is_permit, false, "Deny");
        });
        if !self.is_permit {
            let mut valid = true;
            if !request.effective_caller().is_human()
                && matches!(
                    self.deny.scope,
                    Scope::Attempt { .. } | Scope::ToolCall(_) | Scope::CellRun { .. }
                )
                && let Err(error) = self.show_denial_scope(ui, request)
            {
                ui.colored_label(ui.visuals().error_fg_color, error.to_string());
                valid = false;
            }
            ui.label("Reason");
            ui.text_edit_multiline(&mut self.deny.reason);
            ui.horizontal(|ui| {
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
        let p = &mut self.permit;
        if force {
            ui.label("One call");
        } else {
            ui.horizontal_wrapped(|ui| {
                if let Ok(Draft::Permit(once)) = Draft::allow_once(request) {
                    ui.selectable_value(&mut p.scope, once.scope, "One call");
                }
                if let Ok(cell) = Scope::cell(&request.scope_context, request.origin, false) {
                    ui.selectable_value(&mut p.scope, cell, "This cell");
                }
                if let Some(id) = request.scope_context.effective_notebook_id() {
                    ui.selectable_value(
                        &mut p.scope,
                        Scope::Notebook {
                            notebook_id: id.to_owned(),
                            origin: request.origin,
                        },
                        "This notebook",
                    );
                }
                if let Some(id) = &request.scope_context.thread_id {
                    ui.selectable_value(&mut p.scope, Scope::Thread(id.clone()), "This chat");
                }
            });
        }
        let single = matches!(
            p.scope,
            Scope::Attempt { .. } | Scope::CellRun { .. } | Scope::ToolCall(_)
        );
        if !single
            && let Ok(fields) = ShellRuleExpression::denial_arguments(request)
            && !fields.is_empty()
        {
            ui.collapsing("Match selected arguments", |ui| {
                ui.label("Select fields to match. Leave all clear for an exact match.");
                Self::select_fields(ui, fields, &mut self.permit_fields);
            });
        }
        if single || self.permit_fields.is_empty() {
            if let Some(args) = request.canonical_arguments.clone() {
                p.argument_match = Arguments::StructurallyEquivalent(args);
            }
        } else {
            match Arguments::selected_fields(request, &self.permit_fields) {
                Ok(selected) => p.argument_match = selected,
                Err(error) => {
                    ui.colored_label(ui.visuals().error_fg_color, error.to_string());
                    return false;
                }
            }
        }
        let mut errors = Vec::new();
        if single {
            p.grant_timespan = None;
            p.max_uses = Some(1);
            self.timespan.clear();
        }
        ui.add_enabled_ui(!single, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label("Max uses");
                ui.add(DragValue::new(p.max_uses.get_or_insert(1)).range(1..=u64::MAX));
                ui.label("Grant timespan");
                ui.text_edit_singleline(&mut self.timespan);
            });
        });
        p.grant_timespan = if self.timespan.trim().is_empty() {
            None
        } else {
            match self.timespan.parse() {
                Ok(span) => Some(span),
                Err(_) => {
                    errors.push("Enter a valid timespan such as PT1H".into());
                    None
                }
            }
        };
        if request.scope_context.tool_call_id.is_some() {
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(
                    &mut p.output_disclosure,
                    Output::ShareAutomatically,
                    "Share automatically",
                );
                ui.selectable_value(
                    &mut p.output_disclosure,
                    Output::ReviewOutputFirst,
                    "Review output first",
                );
                ui.selectable_value(
                    &mut p.output_disclosure,
                    Output::KeepHiddenFromModel,
                    "Keep hidden",
                );
            });
        }
        ui.horizontal(|ui| {
            ui.label("Note");
            ui.text_edit_singleline(p.note.get_or_insert_default());
        });
        errors.extend(p.validate().err().unwrap_or_default());
        for error in &errors {
            ui.colored_label(ui.visuals().error_fg_color, error);
        }
        errors.is_empty()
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
    use cloud_terrastodon_execution::OperationAuthorizationScopeContext;
    use cloud_terrastodon_execution::ValueProvenance;
    use cloud_terrastodon_shell::CloudTerrastodonShellExpression;
    use eframe::egui::Context;
    use eframe::egui::Event;
    use eframe::egui::RawInput;
    use eframe::egui::accesskit::Action;
    use eframe::egui::accesskit::ActionRequest;
    use eframe::egui::accesskit::TreeId;
    #[test]
    fn persistent_denial_requires_an_explicit_visible_match() -> Result<()> {
        let expr: CloudTerrastodonShellExpression = "echo hello".parse()?;
        let mut req = expr
            .review_notebook_with_variables(&Default::default())?
            .unwrap()[0]
            .to_decision_request(
                ExecutionOrigin::Agent,
                OperationAuthorizationScopeContext::default().with_tool_call_id("call"),
            );
        let mut editor = ReviewResponseDraftEditor::new(&req)?;
        editor.is_permit = false;
        assert!(editor.saved_denial(&req)?.is_none());
        editor.save_denial = true;
        assert!(editor.saved_denial(&req).is_err());
        editor.match_fields.push("text".into());
        assert!(editor.saved_denial(&req)?.is_some());
        editor.is_permit = true;
        assert!(editor.saved_denial(&req)?.is_none());
        editor.is_permit = false;
        req.argument_provenance.insert(
            FieldProvenancePath::parse("text")?,
            ValueProvenance::new().mark_hidden(),
        );
        assert!(editor.saved_denial(&req).is_err());
        Ok(())
    }

    #[test]
    fn chat_and_cell_keep_both_forms_across_frames() -> Result<()> {
        for context in [
            OperationAuthorizationScopeContext::default().with_tool_call_id("call"),
            OperationAuthorizationScopeContext::default()
                .with_notebook_id("book")
                .with_cell_id("cell")
                .with_new_cell_run("digest".into()),
        ] {
            let expr: CloudTerrastodonShellExpression = "echo hello".parse()?;
            let req = expr
                .review_notebook_with_variables(&Default::default())?
                .unwrap()[0]
                .to_decision_request(ExecutionOrigin::Agent, context);
            let mut editor = ReviewResponseDraftEditor::new(&req)?;
            editor.permit.note = Some("keep".into());
            editor.deny.reason = "reason".into();
            editor.permit.grant_timespan = Some("PT1H".parse()?);
            let ctx = Context::default();
            ctx.enable_accesskit();
            for (frame, choice) in [true, false, true].into_iter().enumerate() {
                editor.is_permit = choice;
                let mut frame_output = ctx.run_ui(Default::default(), |ui| {
                    let valid = editor.show(ui, &req, false);
                    assert!(valid, "frame {frame}");
                    ReviewResponseDraftEditor::submit(ui, valid);
                });
                frame_output.textures_delta.clear();
            }
            assert_eq!(editor.permit.note.as_deref(), Some("keep"));
            assert_eq!(editor.deny.reason, "reason");
            assert_eq!(editor.permit.output_disclosure, Output::ShareAutomatically);
            let mut frame = ctx.run_ui(Default::default(), |ui| {
                ReviewResponseDraftEditor::submit(ui, true);
            });
            frame.textures_delta.clear();
            let tree = frame.platform_output.accesskit_update.unwrap();
            assert!(
                !tree
                    .nodes
                    .iter()
                    .any(|(_, n)| n.label() == Some("Allow once"))
            );
            let target = tree
                .nodes
                .iter()
                .find(|(_, n)| n.label() == Some("Submit"))
                .unwrap()
                .0;
            let click = Event::AccessKitActionRequest(ActionRequest {
                action: Action::Click,
                target_tree: TreeId::ROOT,
                target_node: target,
                data: None,
            });
            let mut clicked = false;
            let mut frame_output = ctx.run_ui(
                RawInput {
                    events: vec![click],
                    ..Default::default()
                },
                |ui| {
                    clicked = ReviewResponseDraftEditor::submit(ui, true);
                },
            );
            frame_output.textures_delta.clear();
            assert!(clicked);
            let mut hidden = req.clone();
            hidden.argument_provenance.insert(
                FieldProvenancePath::parse("input")?,
                ValueProvenance::new().mark_hidden(),
            );
            assert_eq!(
                ReviewResponseDraftEditor::new(&hidden)?
                    .permit
                    .output_disclosure,
                Output::KeepHiddenFromModel
            );
        }
        Ok(())
    }
}
