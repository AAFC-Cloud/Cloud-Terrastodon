use super::agent_chat_shell_rule_draft::AgentChatShellRuleDraft;
use crate::inventory_table::show_inventory_table;
use cloud_terrastodon_shell::AgentRuleDefinition;
use cloud_terrastodon_shell::AgentRuleId;
use cloud_terrastodon_shell::AgentRuleRecord;
use cloud_terrastodon_shell::AgentRuleState;
use cloud_terrastodon_shell::ShellRuleExpression;
use eframe::egui::Button;
use eframe::egui::CollapsingHeader;
use eframe::egui::Label;
use eframe::egui::RichText;
use eframe::egui::TextEdit;
use eframe::egui::Ui;
use egui_extras::Column;
use teamy_tracing::gui::escape_display;

pub(super) fn show_rule_reviews<'a>(
    ui: &mut Ui,
    records: &'a [AgentRuleRecord],
) -> Option<(&'a AgentRuleRecord, bool)> {
    let mut ordered: Vec<_> = records.iter().collect();
    ordered.sort_by_key(|record| {
        record.current.state != AgentRuleState::DisabledAwaitingReview
            && record.current.diagnostic.is_none()
    });
    ui.heading("Rules");
    let mut decision = None;
    let narrow = ui.available_width() < 600.0;
    show_inventory_table(ui, |table| {
        table
            .id_salt(("agent-rule-reviews", narrow))
            .column(Column::exact(if narrow { 80.0 } else { 188.0 }))
            .column(
                Column::initial(if narrow { 90.0 } else { 210.0 })
                    .at_most(if narrow { 110.0 } else { 320.0 })
                    .clip(true),
            )
            .column(Column::remainder().clip(true))
            .max_scroll_height(260.0)
            .header(28.0, |mut header| {
                for label in ["Actions", "Rule ID", "Expression and status"] {
                    header.col(|ui| {
                        ui.label(label);
                    });
                }
            })
            .body(|body| {
                body.rows(72.0, ordered.len(), |mut row| {
                    let record = ordered[row.index()];
                    row.col(|ui| {
                        ui.vertical(|ui| {
                            let state = record.current.state.label();
                            if record.current.diagnostic.is_some() {
                                ui.add(
                                    Label::new(
                                        RichText::new(state).color(ui.visuals().error_fg_color),
                                    )
                                    .truncate(),
                                );
                            } else {
                                ui.add(Label::new(RichText::new(state).weak()).truncate());
                            }
                            ui.push_id(record.id.as_str(), |ui| {
                                let mut actions = |ui: &mut Ui| {
                                    if record.current.diagnostic.is_none()
                                        && record.current.state != AgentRuleState::Enabled
                                        && ui.button("Enable").clicked()
                                    {
                                        decision = Some((record, true));
                                    }
                                    if record.current.state != AgentRuleState::Disabled {
                                        let label = if record.active().is_some() {
                                            "Disable rule"
                                        } else {
                                            "Keep disabled"
                                        };
                                        if ui.button(label).clicked() {
                                            decision = Some((record, false));
                                        }
                                    }
                                };
                                if narrow {
                                    ui.menu_button("Actions", &mut actions);
                                } else {
                                    ui.horizontal(actions);
                                }
                            });
                        });
                    });
                    row.col(|ui| {
                        ui.add(
                            Label::new(RichText::new(record.id.as_str()).monospace()).truncate(),
                        )
                        .on_hover_text(record.id.as_str());
                        let kind = match &record.current.definition {
                            AgentRuleDefinition::BuiltInShell { .. } => "Built-in",
                            AgentRuleDefinition::Shell { .. } => "User",
                            AgentRuleDefinition::Legacy { .. } => "Legacy",
                        };
                        ui.weak(format!("{kind} · Revision {}", record.current.revision));
                    });
                    row.col(|ui| {
                        let description = describe_definition(&record.current.definition);
                        ui.add(Label::new(description.as_str()).truncate())
                            .on_hover_text(description);
                        if let Some(expression) = record.current.definition.shell_expression() {
                            let source = escape_display(expression.as_str());
                            ui.add(
                                Label::new(RichText::new(source.as_str()).monospace().small())
                                    .truncate(),
                            )
                            .on_hover_text(source);
                        }
                        if let Some(diagnostic) = &record.current.diagnostic {
                            let text = escape_display(diagnostic);
                            ui.add(
                                Label::new(
                                    RichText::new(text.as_str()).color(ui.visuals().error_fg_color),
                                )
                                .truncate(),
                            )
                            .on_hover_text(text);
                        }
                        if let Some(previous) = &record.previous {
                            let (state, detail) = match &previous.diagnostic {
                                Some(diagnostic) => ("unresolved", escape_display(diagnostic)),
                                None => {
                                    ("remains enabled", describe_definition(&previous.definition))
                                }
                            };
                            ui.weak(format!("Revision {} {state}", previous.revision))
                                .on_hover_text(detail);
                        }
                    });
                });
            });
    });
    decision
}

/// Author a new user `ct` shell authorization rule with live static pre-flight validation.
pub(super) fn show_shell_rule_authoring(
    ui: &mut Ui,
    draft: &mut AgentChatShellRuleDraft,
) -> Option<(Option<AgentRuleId>, ShellRuleExpression, Option<String>)> {
    let mut submitted = None;
    CollapsingHeader::new("Add shell rule")
        .id_salt("agent-chat-add-shell-rule")
        .default_open(false)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label("Rule ID");
                ui.add(
                    TextEdit::singleline(&mut draft.id)
                        .hint_text("optional (for example, allow-personal-rg)")
                        .desired_width(240.0),
                );
            });
            ui.horizontal(|ui| {
                ui.label("Description");
                ui.add(
                    TextEdit::singleline(&mut draft.description)
                        .hint_text("optional human-readable summary")
                        .desired_width(360.0),
                );
            });
            ui.label("Shell rule expression");
            ui.add(
                TextEdit::multiline(&mut draft.expression)
                    .code_editor()
                    .desired_rows(3)
                    .desired_width(f32::INFINITY)
                    .hint_text(
                        r#"if { $request.operation | is '"..."' } { permit --timespan PT8H --equivalent-args }"#,
                    ),
            );
            let validation = if draft.expression.trim().is_empty() {
                None
            } else {
                Some(draft.validate())
            };
            if let Some(Err(error)) = &validation {
                ui.colored_label(
                    ui.visuals().error_fg_color,
                    escape_display(&format!("Static validation failed: {error:#}")),
                );
            }
            let can_save = matches!(validation, Some(Ok(_)));
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(can_save, Button::new("Save rule proposal"))
                    .clicked()
                    && let Some(Ok(valid)) = validation
                {
                    submitted = Some(valid);
                    draft.clear();
                }
                if (!draft.id.is_empty()
                    || !draft.description.is_empty()
                    || !draft.expression.is_empty())
                    && ui.button("Clear").clicked()
                {
                    draft.clear();
                }
            });
        });
    submitted
}

fn describe_definition(definition: &AgentRuleDefinition) -> String {
    escape_display(&definition.summary())
}

#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_shell::AgentRuleRevision;
    use eframe::egui::Context;
    use eframe::egui::Pos2;
    use eframe::egui::RawInput;
    use eframe::egui::Rect;
    use eframe::egui::Shape;
    use eframe::egui::Vec2;

    #[test]
    fn long_legacy_rule_actions_stay_visible_after_resize() {
        let record = AgentRuleRecord {
            id: "long-rule".parse().unwrap(),
            current: AgentRuleRevision {
                revision: 1,
                state: AgentRuleState::DisabledAwaitingReview,
                diagnostic: Some("diagnostic".repeat(1000)),
                definition: AgentRuleDefinition::Legacy {
                    description: "x".repeat(8000),
                },
            },
            previous: None,
        };
        let context = Context::default();
        for (width, expected) in [
            (900., "Keep disabled"),
            (310., "Actions"),
            (800., "Keep disabled"),
        ] {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(width, 260.))),
                ..Default::default()
            };
            let mut output = context.run_ui(input, |ui| {
                show_rule_reviews(ui, std::slice::from_ref(&record));
            });
            output.textures_delta.clear();
            let visible = output
                .shapes
                .iter()
                .filter(|shape| match &shape.shape {
                    Shape::Text(text) if text.galley.text().starts_with(expected) => {
                        let right = text.pos.x + text.galley.size().x;
                        right <= width && right <= shape.clip_rect.right() + 1.
                    }
                    _ => false,
                })
                .count();
            assert!(
                visible >= if expected == "Actions" { 2 } else { 1 },
                "{width}: {expected}"
            );
        }
    }
}
