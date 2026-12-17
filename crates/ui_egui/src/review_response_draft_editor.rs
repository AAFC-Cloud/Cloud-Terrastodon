use cloud_terrastodon_execution::{
    DenyContinuationMode, DenyResponseDraft, OperationAuthorizationDecisionRequest as Request,
    OperationAuthorizationScope as Scope, OutputDisclosureChoice as Output, PermitResponseDraft,
    ReviewResponseDraft as Draft,
};
use eframe::egui::{Button, DragValue, Ui};
use eyre::{Result, bail};

/// Both forms survive changes of the active review decision.
pub(crate) struct ReviewResponseDraftEditor {
    pub permit: PermitResponseDraft,
    pub deny: DenyResponseDraft,
    pub is_permit: bool,
    timespan: String,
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
        })
    }
    pub fn draft(&self) -> Draft {
        if self.is_permit {
            Draft::Permit(self.permit.clone())
        } else {
            Draft::Deny(self.deny.clone())
        }
    }
    pub fn show(&mut self, ui: &mut Ui, request: &Request, force: bool) -> bool {
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.is_permit, true, "Permit");
            ui.selectable_value(&mut self.is_permit, false, "Deny");
        });
        if !self.is_permit {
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
            return true;
        }
        let p = &mut self.permit;
        if !force {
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
        let single = matches!(p.scope, Scope::CellRun { .. } | Scope::ToolCall(_));
        let mut errors = p.validate().err().unwrap_or_default();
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
        for error in &errors {
            ui.colored_label(ui.visuals().error_fg_color, error);
        }
        errors.is_empty() && p.validate().is_ok()
    }
    pub fn buttons(ui: &mut Ui, valid: bool) -> (bool, bool) {
        let once = ui.add_enabled(valid, Button::new("Allow once")).clicked();
        (
            once,
            once || ui.add_enabled(valid, Button::new("Submit")).clicked(),
        )
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_execution::{ExecutionOrigin, OperationAuthorizationScopeContext};
    use cloud_terrastodon_execution::{FieldProvenancePath, ValueProvenance};
    use cloud_terrastodon_shell::CloudTerrastodonShellExpression;
    use eframe::egui::{
        Context, Event, RawInput,
        accesskit::{Action, ActionRequest, TreeId},
    };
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
                    assert_eq!(valid, frame != 0);
                    ReviewResponseDraftEditor::buttons(ui, valid);
                });
                frame_output.textures_delta.clear();
            }
            assert_eq!(editor.permit.note.as_deref(), Some("keep"));
            assert_eq!(editor.deny.reason, "reason");
            assert_eq!(editor.permit.output_disclosure, Output::ShareAutomatically);
            let mut frame = ctx.run_ui(Default::default(), |ui| {
                ReviewResponseDraftEditor::buttons(ui, true);
            });
            frame.textures_delta.clear();
            let tree = frame.platform_output.accesskit_update.unwrap();
            let target = tree
                .nodes
                .iter()
                .find(|(_, n)| n.label() == Some("Allow once"))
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
                    clicked = ReviewResponseDraftEditor::buttons(ui, true) == (true, true);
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
