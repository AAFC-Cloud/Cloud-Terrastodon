use super::agent_chat_bubble_palette::AgentChatBubblePalette;
use super::agent_chat_command_view_mode::AgentChatCommandViewMode;
use super::agent_chat_terminal_style::AgentChatTerminalStyle;
use super::agent_chat_tool_logs::AgentChatToolLogs;
use super::agent_chat_tool_result::AgentChatToolResult;
use super::agent_chat_transcript::bubble_header_actions_width;
use super::agent_chat_transcript::show_aligned_bubble;
use super::agent_chat_transcript::show_bubble_header_with_actions;
use super::durable_chat::gate;
use super::durable_grant_promotion::DurableGrantPromotion;
use super::estimate_text_tokens::estimate_text_tokens;
use super::review_stage_details::show_stage_details;
use super::transcript_copy::TranscriptCopy;
use crate::format_token_count::format_token_count;
use crate::portal_tab_open::PortalTabOpen;
use crate::response_tooltip::ResponseTooltip;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_shell::AgentApprovalRule;
use cloud_terrastodon_shell::agent_chat::ChatGate;
use cloud_terrastodon_shell::agent_chat::ChatReviewStage;
use cloud_terrastodon_shell::agent_chat::ChatToolCall;
use eframe::egui::Align;
use eframe::egui::Button;
use eframe::egui::RichText;
use eframe::egui::Ui;
use eyre::Result;
use std::collections::HashMap;
use std::time::Duration;
use teamy_cancellation::CancellationScope;
use teamy_tracing::gui::escape_display;

/// Presentation state for one recorded call. The transcript owns the call and its decisions.
#[derive(Default)]
pub(super) struct DurableToolCallCard {
    view_mode: AgentChatCommandViewMode,
    promotions: HashMap<usize, DurableGrantPromotion>,
    copy_error: Option<String>,
}

impl DurableToolCallCard {
    #[allow(
        clippy::too_many_arguments,
        reason = "Live output, logs, navigation and stage actions belong to the surrounding chat."
    )]
    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        call: &ChatToolCall,
        error: Option<&str>,
        result: Option<&AgentChatToolResult>,
        scope: &CancellationScope,
        navigation: &mut Option<PortalTabOpen>,
        logs: Option<&mut AgentChatToolLogs>,
        mut stage_actions: impl FnMut(&mut Ui, usize, &mut DurableGrantPromotion) -> Result<()>,
    ) -> Result<()> {
        let command = call.expression()?;
        let style = AgentChatBubblePalette::for_ui(ui).tool;
        let paired_label = if error.is_some() {
            "Copy with error"
        } else {
            "Copy with output"
        };
        let actions_width = bubble_header_actions_width(ui, &["Copy command", paired_label]);
        let (_, response) = show_aligned_bubble(
            ui,
            Align::Min,
            ui.available_width().min(880.0),
            style,
            |ui| {
                show_bubble_header_with_actions(
                    ui,
                    actions_width,
                    true,
                    |ui| {
                        ui.label(RichText::new("Tool command").strong().color(style.label));
                        ui.weak(format!(
                            "≈{} text tokens · {}",
                            format_token_count(estimate_text_tokens(&command)),
                            gate(&call.execution),
                        ));
                    },
                    |ui| {
                        let copy = ui.add(Button::new("Copy command").frame_when_inactive(false));
                        let paired = ui.add(Button::new(paired_label).frame_when_inactive(false));
                        if copy.clicked() || paired.clicked() {
                            let (typed, text) = if copy.clicked() {
                                (None, None)
                            } else if let Some(error) = error {
                                (None, Some(error))
                            } else {
                                (result, call.local_text())
                            };
                            self.copy_error = match TranscriptCopy::tool_command(
                                ui, &command, typed, text, scope,
                            ) {
                                Ok(()) => None,
                                Err(error) => Some(format!("Copy failed · {error:#}")),
                            };
                        }
                    },
                );
                if let Some(message) = &self.copy_error {
                    ui.colored_label(ui.visuals().error_fg_color, message);
                }
                ui.horizontal_wrapped(|ui| {
                    for mode in AgentChatCommandViewMode::ALL {
                        ui.selectable_value(&mut self.view_mode, mode, mode.label());
                    }
                });
                for (index, stage) in call.stages.iter().enumerate() {
                    ui.push_id((call.id, index), |ui| {
                        self.show_stage(ui, stage, index, &call.execution, scope, navigation);
                        stage_actions(ui, index, self.promotions.entry(index).or_default())
                    })
                    .inner?;
                }
                if let Some(logs) = logs {
                    logs.show(ui);
                }
                ui.collapsing("Tool details", |ui| Self::details(ui, call));
                Ok(())
            },
        );
        response
    }

    fn show_stage(
        &self,
        ui: &mut Ui,
        recorded: &ChatReviewStage,
        index: usize,
        execution: &ChatGate,
        scope: &CancellationScope,
        navigation: &mut Option<PortalTabOpen>,
    ) {
        let stage = &recorded.review.stage;
        let evaluation = &recorded.review.evaluation;
        let status = match evaluation.effective_rule {
            _ if !stage.will_execute => "Skipped · type inspection",
            AgentApprovalRule::Deny => "Denied by rule",
            _ if *execution == ChatGate::Denied => "Blocked",
            AgentApprovalRule::Allow if evaluation.matched_permit.is_some() => "Active grant",
            AgentApprovalRule::Allow => "Allowed by policy",
            AgentApprovalRule::Ask => gate(execution),
        };
        let format = self.view_mode.preview_format();
        ui.horizontal_wrapped(|ui| {
            if format.is_some() {
                let name = stage
                    .operation_name
                    .rsplit("::")
                    .next()
                    .unwrap_or(&stage.operation_name);
                let prefix = if index == 0 { "" } else { "| " };
                ui.monospace(escape_display(&format!("{prefix}{name}")))
                    .tooltip_above(escape_display(&stage.operation_name));
            } else if index == 0 {
                AgentChatTerminalStyle::show_command(ui, &stage.invocation);
            } else {
                AgentChatTerminalStyle::show_command_line(ui, &format!("| {}", stage.invocation));
            }
            ui.label(
                RichText::new(status)
                    .small()
                    .background_color(ui.visuals().faint_bg_color),
            );
        });
        if let Some(format) = format {
            // Reflected argument snapshots are live only. After reopening, use the
            // recorded argument values without re-parsing or resolving the command.
            let saved;
            let output = if let Some(snapshot) = &stage.args_snapshot {
                snapshot.output()
            } else {
                saved = match &recorded.arguments {
                    Some(arguments) => CliOutput::facet(arguments.value.clone()),
                    None => CliOutput::facet(stage.arguments.clone()),
                };
                &saved
            };
            let id = ui.make_persistent_id("stage-args");
            AgentChatToolResult::show_cli_output_in_format(
                ui, output, id, format, None, scope, false, navigation,
            );
        }
    }

    fn details(ui: &mut Ui, call: &ChatToolCall) {
        ui.label(format!(
            "{} · execution {} · sharing {} · {}",
            call.id,
            gate(&call.execution),
            gate(&call.disclosure),
            humantime::format_duration(Duration::from_millis(call.execution_millis))
        ));
        for (index, recorded) in call.stages.iter().enumerate() {
            ui.push_id((call.id, index), |ui| {
                ui.monospace(escape_display(&recorded.review.stage.invocation));
                show_stage_details(ui, recorded);
                for rule in &recorded.review.evaluation.matched_rule_ids {
                    ui.label(escape_display(&format!("Matched · {rule}")));
                }
            });
        }
    }
}
