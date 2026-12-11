use super::agent_chat_deferred_permit_stage::AgentChatDeferredPermitStage;
use super::agent_chat_review_decision::AgentChatReviewDecision;
use super::agent_chat_review_reply::AgentChatReviewReply;
use super::agent_chat_rule_refinement::AgentChatRuleRefinement;
use super::agent_chat_terminal_style::AgentChatTerminalStyle;
use super::agent_chat_tool_result::AgentChatToolResult;
use super::agent_chat_tool_result_status::AgentChatToolResultStatus;
use crate::portal_tab_open::PortalTabOpen;
use cloud_terrastodon_execution::OperationAuthorizationScopeContext;
use eframe::egui::Button;
use eframe::egui::ScrollArea;
use eframe::egui::TextEdit;
use eframe::egui::Ui;
use teamy_cancellation::CancellationScope;
use tokio::sync::oneshot::Sender;

/// One decision tied to a particular tool or command in an active turn.
pub(super) struct AgentChatReview {
    pub title: &'static str,
    pub summary: String,
    pub notes: Vec<&'static str>,
    pub tool_result_index: Option<usize>,
    pub awaiting_output_disclosure: bool,
    pub deferred_stages: Vec<AgentChatDeferredPermitStage>,
    pub offer_scoped_permits: bool,
    pub scope_context: OperationAuthorizationScopeContext,
    pub deny_reason: String,
    pub answer: Sender<AgentChatReviewReply>,
}

impl AgentChatReview {
    pub(super) fn has_deferred_permits(&self) -> bool {
        !self.deferred_stages.is_empty()
    }

    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        result: Option<&AgentChatToolResult>,
        scope: &CancellationScope,
        navigation: &mut Option<PortalTabOpen>,
        refinement: &mut Option<AgentChatRuleRefinement>,
    ) -> Option<AgentChatReviewReply> {
        ui.strong(self.title);
        let has_result = self.tool_result_index.is_some();
        let result = result.filter(|result| Some(result.index) == self.tool_result_index);
        let can_share = !self.awaiting_output_disclosure
            || result
                .is_some_and(|result| result.status == AgentChatToolResultStatus::AwaitingApproval);
        if has_result {
            ui.label(&self.summary);
            if result.is_none() {
                ui.weak("The result is unavailable for review.");
            }
        } else {
            ScrollArea::vertical()
                .id_salt(self.title)
                .max_height(140.0)
                .show(ui, |ui| {
                    AgentChatTerminalStyle::show_command(ui, &self.summary);
                    for note in &self.notes {
                        ui.label(*note);
                    }
                });
        }

        if !self.deferred_stages.is_empty() {
            ui.add_space(4.0);
            if self.awaiting_output_disclosure {
                ui.weak("Permit for future calls (optional before sharing or withholding):");
            }
            for (index, stage) in self.deferred_stages.iter_mut().enumerate() {
                let requested = ui
                    .push_id(("deferred-stage", index), |ui| {
                        stage.show(
                            ui,
                            self.awaiting_output_disclosure,
                            self.offer_scoped_permits,
                            &self.scope_context,
                        )
                    })
                    .inner;
                if requested.is_some() {
                    *refinement = requested;
                }
            }
        }

        let reply = if !has_result || self.awaiting_output_disclosure {
            let decision = ui
                .horizontal_wrapped(|ui| {
                    let approve = if self.awaiting_output_disclosure {
                        "Share once"
                    } else {
                        "Approve once"
                    };
                    let clicked = if ui.add_enabled(can_share, Button::new(approve)).clicked() {
                        Some(AgentChatReviewDecision::Approve(()))
                    } else if ui.button("Deny and continue").clicked() {
                        Some(AgentChatReviewDecision::deny_and_continue(Some(
                            self.deny_reason.clone(),
                        )))
                    } else if ui.button("Deny and stop").clicked() {
                        Some(AgentChatReviewDecision::deny_and_stop(Some(
                            self.deny_reason.clone(),
                        )))
                    } else {
                        None
                    };
                    ui.add(
                        TextEdit::singleline(&mut self.deny_reason)
                            .desired_width(220.0)
                            .hint_text("Optional deny reason…"),
                    );
                    clicked
                })
                .inner;
            decision.map(|decision| {
                let promoted_permissions = if matches!(
                    decision,
                    AgentChatReviewDecision::DenyAndStop { .. }
                ) {
                    Vec::new()
                } else {
                    self.deferred_stages
                        .iter_mut()
                        .filter_map(AgentChatDeferredPermitStage::take_promotion)
                        .collect()
                };
                AgentChatReviewReply {
                    decision,
                    promoted_permissions,
                }
            })
        } else if self
            .deferred_stages
            .iter()
            .all(AgentChatDeferredPermitStage::is_decided)
        {
            Some(AgentChatReviewReply {
                decision: AgentChatReviewDecision::Approve(()),
                promoted_permissions: self
                    .deferred_stages
                    .iter_mut()
                    .filter_map(AgentChatDeferredPermitStage::take_promotion)
                    .collect(),
            })
        } else {
            let decision = ui
                .horizontal_wrapped(|ui| {
                    let clicked = if ui
                        .button("Deny and continue")
                        .on_hover_text(
                            "Keep this tool result private, do not grant future permits, and let the model continue.",
                        )
                        .clicked()
                    {
                        Some(AgentChatReviewDecision::deny_and_continue(Some(
                            self.deny_reason.clone(),
                        )))
                    } else if ui
                        .button("Deny and stop")
                        .on_hover_text(
                            "Keep this tool result private, do not grant future permits, and stop the reply.",
                        )
                        .clicked()
                    {
                        Some(AgentChatReviewDecision::deny_and_stop(Some(
                            self.deny_reason.clone(),
                        )))
                    } else {
                        None
                    };
                    ui.add(
                        TextEdit::singleline(&mut self.deny_reason)
                            .desired_width(220.0)
                            .hint_text("Optional deny reason…"),
                    );
                    clicked
                })
                .inner;
            decision.map(AgentChatReviewReply::decision_only)
        };

        if reply.is_none()
            && let Some(result) = result
        {
            result.show_preview(ui, None, scope, false, navigation);
        }
        reply
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent_chat::agent_chat_pipeline_permission::AgentChatPipelinePermission;
    use cloud_terrastodon_app::CliOutput;
    use cloud_terrastodon_execution::OperationAuthorizationScope;
    use cloud_terrastodon_shell::CloudTerrastodonShellExpression;
    use eframe::egui::Context;
    use eframe::egui::Event;
    use eframe::egui::Pos2;
    use eframe::egui::RawInput;
    use eframe::egui::Rect;
    use eframe::egui::Vec2;
    use eframe::egui::accesskit::Action;
    use eframe::egui::accesskit::ActionRequest;
    use eframe::egui::accesskit::TreeId;
    use teamy_cancellation::CancellationToken;
    use tokio::sync::oneshot;

    #[test]
    fn post_run_deferred_review_can_grant_thread_permit_in_one_click() -> eyre::Result<()> {
        let stage = "az resource-group list --account personal --tenant personal"
            .parse::<CloudTerrastodonShellExpression>()?
            .review_read_only()?
            .remove(0);
        let scope_context = OperationAuthorizationScopeContext::default()
            .with_thread_id("thread-post-run")
            .with_turn_id("turn-1")
            .with_tool_call_id("call-1");
        let (answer, _rx) = oneshot::channel();
        let mut review = AgentChatReview {
            title: "Permit command for future calls",
            summary: "Tool result #0 · Shared".to_owned(),
            notes: Vec::new(),
            tool_result_index: Some(0),
            awaiting_output_disclosure: false,
            deferred_stages: vec![AgentChatDeferredPermitStage::new(stage, &scope_context)],
            offer_scoped_permits: true,
            scope_context,
            deny_reason: String::new(),
            answer,
        };
        let result = AgentChatToolResult {
            index: 0,
            output: CliOutput::facet(String::from("preview body")),
            status: AgentChatToolResultStatus::Shared,
            model_text: Some("\"preview body\"".to_owned()),
            estimated_response_tokens: Some(4),
            execution_duration: None,
        };
        let ctx = Context::default();
        ctx.enable_accesskit();
        let mut final_reply = None;
        CancellationToken::new().with_scope(|scope| {
            let mut draw = |events| {
                let mut reply = None;
                let mut frame = ctx.run_ui(
                    RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(720.0, 480.0))),
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        reply = review.show(ui, Some(&result), &scope, &mut None, &mut None);
                    },
                );
                frame.textures_delta.clear();
                (frame, reply)
            };
            let (first, first_reply) = draw(Vec::new());
            assert!(first_reply.is_none());
            let tree = first.platform_output.accesskit_update.unwrap();
            let (target, _) = tree
                .nodes
                .iter()
                .find(|(_, node)| node.label() == Some("Grant permit (This notebook, 8 hours)"))
                .expect("expected Grant permit button in deferred post-run review");
            let (_, clicked_reply) = draw(vec![Event::AccessKitActionRequest(ActionRequest {
                action: Action::Click,
                target_tree: TreeId::ROOT,
                target_node: *target,
                data: None,
            })]);
            // Next frame resolves immediately once all deferred stages are decided.
            final_reply = clicked_reply.or_else(|| draw(Vec::new()).1);
            eyre::Ok(())
        })?;

        let reply = final_reply.expect("expected deferred review reply after clicking Grant permit");
        assert!(matches!(reply.decision, AgentChatReviewDecision::Approve(())));
        assert_eq!(reply.promoted_permissions.len(), 1);
        let (_, AgentChatPipelinePermission::RecordPermit(permit)) = &reply.promoted_permissions[0]
        else {
            panic!("expected RecordPermit promotion");
        };
        assert_eq!(
            permit.scope,
            OperationAuthorizationScope::Thread("thread-post-run".to_owned())
        );
        Ok(())
    }

    #[test]
    fn post_run_deferred_review_can_deny_and_continue_with_reason() -> eyre::Result<()> {
        use eframe::egui::accesskit::Role;

        let stage = "az resource-group list --account personal --tenant personal"
            .parse::<CloudTerrastodonShellExpression>()?
            .review_read_only()?
            .remove(0);
        let scope_context = OperationAuthorizationScopeContext::default()
            .with_thread_id("thread-post-run-deny")
            .with_turn_id("turn-1")
            .with_tool_call_id("call-1");
        let (answer, _rx) = oneshot::channel();
        let mut review = AgentChatReview {
            title: "Permit command for future calls",
            summary: "Tool result #0 · Shared".to_owned(),
            notes: Vec::new(),
            tool_result_index: Some(0),
            awaiting_output_disclosure: false,
            deferred_stages: vec![AgentChatDeferredPermitStage::new(stage, &scope_context)],
            offer_scoped_permits: true,
            scope_context,
            deny_reason: String::new(),
            answer,
        };
        let result = AgentChatToolResult {
            index: 0,
            output: CliOutput::facet(String::from("preview body")),
            status: AgentChatToolResultStatus::Shared,
            model_text: Some("\"preview body\"".to_owned()),
            estimated_response_tokens: Some(4),
            execution_duration: None,
        };
        let ctx = Context::default();
        ctx.enable_accesskit();
        let mut final_reply = None;
        CancellationToken::new().with_scope(|scope| {
            let mut draw = |events| {
                let mut reply = None;
                let mut frame = ctx.run_ui(
                    RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(720.0, 480.0))),
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        reply = review.show(ui, Some(&result), &scope, &mut None, &mut None);
                    },
                );
                frame.textures_delta.clear();
                (frame, reply)
            };
            let (first, _) = draw(Vec::new());
            let tree = first.platform_output.accesskit_update.unwrap();
            let (input_target, _) = tree
                .nodes
                .iter()
                .find(|(_, node)| node.role() == Role::TextInput)
                .expect("expected deny reason input in deferred post-run review");
            let (deny_target, _) = tree
                .nodes
                .iter()
                .find(|(_, node)| node.label() == Some("Deny and continue"))
                .expect("expected Deny and continue button in deferred post-run review");
            draw(vec![Event::AccessKitActionRequest(ActionRequest {
                action: Action::Focus,
                target_tree: TreeId::ROOT,
                target_node: *input_target,
                data: None,
            })]);
            draw(vec![Event::Text("too broad, narrow it".to_owned())]);
            let (_, reply) = draw(vec![Event::AccessKitActionRequest(ActionRequest {
                action: Action::Click,
                target_tree: TreeId::ROOT,
                target_node: *deny_target,
                data: None,
            })]);
            final_reply = reply;
            eyre::Ok(())
        })?;

        let reply = final_reply.expect("expected reply after clicking Deny and continue");
        assert!(reply.promoted_permissions.is_empty());
        let AgentChatReviewDecision::DenyAndContinue { reason } = reply.decision else {
            panic!("expected DenyAndContinue decision");
        };
        assert_eq!(reason.as_deref(), Some("too broad, narrow it"));
        Ok(())
    }
}
