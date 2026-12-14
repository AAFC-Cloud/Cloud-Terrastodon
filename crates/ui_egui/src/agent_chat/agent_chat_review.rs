use super::agent_chat_deferred_permit_stage::AgentChatDeferredPermitStage;
use super::agent_chat_deny_follow_up::AgentChatDenyFollowUp;
use super::agent_chat_review_decision::AgentChatReviewDecision;
use super::agent_chat_review_reply::AgentChatReviewReply;
use super::agent_chat_review_response_draft::AgentChatReviewResponseDraft;
use super::agent_chat_rule_refinement::AgentChatRuleRefinement;
use super::agent_chat_terminal_style::AgentChatTerminalStyle;
use super::agent_chat_tool_result::AgentChatToolResult;
use super::agent_chat_tool_result_status::AgentChatToolResultStatus;
use crate::portal_tab_open::PortalTabOpen;
use crate::reflected_value_editor::ReflectedValueEditor;
use cloud_terrastodon_execution::OperationAuthorizationScopeContext;
use eframe::egui::Button;
use eframe::egui::Color32;
use eframe::egui::RichText;
use eframe::egui::ScrollArea;
use eframe::egui::Stroke;
use eframe::egui::Ui;
use eframe::egui::Vec2;
use jiff::Timestamp;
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
    pub response: AgentChatReviewResponseDraft,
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
        self.show_content(ui, result, None, scope, navigation, refinement)
    }

    pub(super) fn show_persisted(
        &mut self,
        ui: &mut Ui,
        output: &str,
        scope: &CancellationScope,
        refinement: &mut Option<AgentChatRuleRefinement>,
    ) -> Option<AgentChatReviewReply> {
        self.show_content(ui, None, Some(output), scope, &mut None, refinement)
    }

    fn show_content(
        &mut self,
        ui: &mut Ui,
        result: Option<&AgentChatToolResult>,
        persisted: Option<&str>,
        scope: &CancellationScope,
        navigation: &mut Option<PortalTabOpen>,
        refinement: &mut Option<AgentChatRuleRefinement>,
    ) -> Option<AgentChatReviewReply> {
        ui.strong(self.title);
        let has_result = self.tool_result_index.is_some() || persisted.is_some();
        let result = result.filter(|result| Some(result.index) == self.tool_result_index);
        let can_share = !self.awaiting_output_disclosure
            || persisted.is_some()
            || result
                .is_some_and(|result| result.status == AgentChatToolResultStatus::AwaitingApproval);
        if let Some(text) = persisted {
            ScrollArea::vertical()
                .id_salt("persisted-output")
                .max_height(220.)
                .show(ui, |ui| {
                    ui.add(
                        eframe::egui::Label::new(eframe::egui::RichText::new(text).monospace())
                            .wrap(),
                    );
                });
        } else if has_result {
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

        ui.add_space(4.0);
        let approve_label = if self.awaiting_output_disclosure {
            "Share output"
        } else if !has_result {
            "Permit"
        } else {
            "Approve"
        };
        let deny_label = if self.awaiting_output_disclosure {
            "Withhold"
        } else {
            "Deny"
        };
        let mut editor = ReflectedValueEditor::new()
            .with_enum_options::<AgentChatReviewResponseDraft>(
                None,
                Some(Box::new(move |index, _| {
                    index != AgentChatReviewResponseDraft::VARIANT_APPROVE || can_share
                })),
                Some(Box::new(move |index, _| {
                    if index == AgentChatReviewResponseDraft::VARIANT_APPROVE {
                        approve_label.to_owned()
                    } else {
                        deny_label.to_owned()
                    }
                })),
            )
            .with_enum::<AgentChatDenyFollowUp>();
        editor.show_grid(
            ui,
            ("agent-chat-review-response", self.title),
            "Decision",
            &mut self.response,
        );

        let show_deferred = !self.deferred_stages.is_empty()
            && if self.awaiting_output_disclosure {
                !self.response.is_deny_and_stop()
            } else {
                matches!(self.response, AgentChatReviewResponseDraft::Approve)
            };
        if show_deferred {
            ui.add_space(4.0);
            if self.awaiting_output_disclosure {
                ui.weak("Future calls (applied on submit):");
            }
            for (index, stage) in self.deferred_stages.iter_mut().enumerate() {
                let requested = ui
                    .push_id(("deferred-stage", index), |ui| {
                        stage.show(ui, self.offer_scoped_permits, &self.scope_context)
                    })
                    .inner;
                if requested.is_some() {
                    *refinement = requested;
                }
            }
        }

        let can_submit =
            can_share || !matches!(self.response, AgentChatReviewResponseDraft::Approve);
        let fill = if can_submit {
            Color32::from_rgb(0, 103, 184)
        } else {
            ui.visuals().widgets.inactive.bg_fill
        };
        let text_color = if can_submit {
            Color32::WHITE
        } else {
            ui.visuals().weak_text_color()
        };
        let submitted = ui
            .add_enabled(
                can_submit,
                Button::new(RichText::new("Submit").strong().color(text_color))
                    .fill(fill)
                    .stroke(Stroke::NONE)
                    .corner_radius(6)
                    .min_size(Vec2::new(72.0, 26.0)),
            )
            .clicked();

        let reply = if submitted { self.build_reply() } else { None };

        if reply.is_none()
            && let Some(result) = result
        {
            result.show_preview(ui, None, scope, false, navigation);
        }
        reply
    }

    fn build_reply(&mut self) -> Option<AgentChatReviewReply> {
        let apply_promotions = if self.awaiting_output_disclosure {
            !self.response.is_deny_and_stop()
        } else {
            matches!(self.response, AgentChatReviewResponseDraft::Approve)
        };
        let mut promoted_permissions = Vec::new();
        if apply_promotions {
            let now = Timestamp::now();
            let mut failed = false;
            for stage in &mut self.deferred_stages {
                match stage.build_promotion(self.offer_scoped_permits, &self.scope_context, now) {
                    Ok(Some(promotion)) => promoted_permissions.push(promotion),
                    Ok(None) => {}
                    Err(_) => failed = true,
                }
            }
            if failed {
                return None;
            }
        }
        let decision = match &self.response {
            AgentChatReviewResponseDraft::Approve => AgentChatReviewDecision::Approve(()),
            AgentChatReviewResponseDraft::Deny(deny) => deny.clone().into_decision(),
        };
        Some(AgentChatReviewReply {
            decision,
            promoted_permissions,
        })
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
    use eframe::egui::accesskit::Role;
    use eframe::egui::accesskit::TreeId;
    use teamy_cancellation::CancellationToken;
    use tokio::sync::oneshot;

    fn click_label(
        ctx: &Context,
        review: &mut AgentChatReview,
        result: &AgentChatToolResult,
        scope: &CancellationScope,
        label: &str,
    ) -> Option<AgentChatReviewReply> {
        let mut draw = |events| {
            let mut reply = None;
            let mut frame = ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(720.0, 480.0))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    reply = review.show(ui, Some(result), scope, &mut None, &mut None);
                },
            );
            frame.textures_delta.clear();
            (frame, reply)
        };
        let (frame, _) = draw(Vec::new());
        let tree = frame.platform_output.accesskit_update.unwrap();
        let (target, _) = tree
            .nodes
            .iter()
            .find(|(_, node)| node.label() == Some(label) || node.value() == Some(label))
            .unwrap_or_else(|| panic!("expected control {label:?} in review"));
        draw(vec![Event::AccessKitActionRequest(ActionRequest {
            action: Action::Click,
            target_tree: TreeId::ROOT,
            target_node: *target,
            data: None,
        })])
        .1
    }

    #[test]
    fn post_run_deferred_review_can_draft_and_submit_thread_permit() -> eyre::Result<()> {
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
            response: AgentChatReviewResponseDraft::default(),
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
            // Switch deferred stage grant from "Keep as once" to "Scoped permit", then submit.
            assert!(click_label(&ctx, &mut review, &result, &scope, "Keep as once").is_none());
            assert!(click_label(&ctx, &mut review, &result, &scope, "Scoped permit").is_none());
            final_reply = click_label(&ctx, &mut review, &result, &scope, "Submit");
            eyre::Ok(())
        })?;

        let reply = final_reply.expect("expected deferred review reply after clicking Submit");
        assert!(matches!(
            reply.decision,
            AgentChatReviewDecision::Approve(())
        ));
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
            response: AgentChatReviewResponseDraft::default(),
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
            // Switch Decision from "Approve" to "Deny".
            assert!(click_label(&ctx, &mut review, &result, &scope, "Approve").is_none());
            assert!(click_label(&ctx, &mut review, &result, &scope, "Deny").is_none());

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
            let (after_deny, _) = draw(Vec::new());
            let tree = after_deny.platform_output.accesskit_update.unwrap();
            // Deferred stage grant options should be hidden while Deny is selected.
            assert!(
                !tree.nodes.iter().any(|(_, node)| {
                    node.label() == Some("Keep as once") || node.value() == Some("Keep as once")
                }),
                "deferred grant controls must be hidden when denying"
            );
            let (input_target, _) = tree
                .nodes
                .iter()
                .find(|(_, node)| node.role() == Role::TextInput)
                .expect("expected deny reason input after switching to Deny");
            draw(vec![Event::AccessKitActionRequest(ActionRequest {
                action: Action::Focus,
                target_tree: TreeId::ROOT,
                target_node: *input_target,
                data: None,
            })]);
            draw(vec![Event::Text("too broad, narrow it".to_owned())]);
            final_reply = click_label(&ctx, &mut review, &result, &scope, "Submit");
            eyre::Ok(())
        })?;

        let reply = final_reply.expect("expected reply after clicking Submit");
        assert!(reply.promoted_permissions.is_empty());
        let AgentChatReviewDecision::DenyAndContinue { reason } = reply.decision else {
            panic!("expected DenyAndContinue decision");
        };
        assert_eq!(reason.as_deref(), Some("too broad, narrow it"));
        Ok(())
    }
}
