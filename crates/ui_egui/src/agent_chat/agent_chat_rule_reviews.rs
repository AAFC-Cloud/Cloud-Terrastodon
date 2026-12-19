use super::agent_chat_shell_rule_draft::AgentChatShellRuleDraft;
use crate::inventory_table::show_inventory_table;
use cloud_terrastodon_shell::AgentRuleDefinition;
use cloud_terrastodon_shell::AgentRuleId;
use cloud_terrastodon_shell::AgentRuleRecord;
use cloud_terrastodon_shell::AgentRuleReviewDecision;
use cloud_terrastodon_shell::AgentRuleState;
use cloud_terrastodon_shell::ShellRuleExpression;
use eframe::egui::Button;
use eframe::egui::CollapsingHeader;
use eframe::egui::Label;
use eframe::egui::RichText;
use eframe::egui::TextEdit;
use eframe::egui::TextStyle;
use eframe::egui::Ui;
use egui_extras::Column;
use teamy_tracing::gui::escape_display;

pub(super) fn show_rule_reviews<'a>(
    ui: &mut Ui,
    records: &'a [AgentRuleRecord],
) -> Option<(&'a AgentRuleRecord, AgentRuleReviewDecision)> {
    let mut ordered: Vec<_> = records.iter().collect();
    ordered.sort_by_key(|record| {
        record.current.state != AgentRuleState::DisabledAwaitingReview
            && record.current.diagnostic.is_none()
    });
    ui.heading("Rules");
    let mut decision = None;
    let narrow = ui.available_width() < 600.0;
    // Leave room for the proposal editor and the approvals table below.
    let line_height = ui
        .text_style_height(&TextStyle::Body)
        .max(ui.spacing().interact_size.y);
    let row_height = 4.0 * (line_height + ui.spacing().item_spacing.y);
    let height = (ui.available_height() * 0.5).max(2.0 * row_height + ui.spacing().item_spacing.y);
    show_inventory_table(ui, |table| {
        table
            .id_salt("agent-rule-reviews")
            .column(Column::initial(188.0).at_least(110.0).clip(true))
            .column(Column::initial(210.0).at_least(80.0).clip(true))
            .column(Column::remainder().clip(true))
            .max_scroll_height(height)
            .header(28.0, |mut header| {
                for label in ["Actions", "Rule ID", "Expression and status"] {
                    header.col(|ui| {
                        ui.label(label);
                    });
                }
            })
            .body(|body| {
                body.rows(row_height, ordered.len(), |mut row| {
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
                                        decision = Some((record, AgentRuleReviewDecision::Enable));
                                    }
                                    if record.current.state != AgentRuleState::Disabled {
                                        let label = if record.active().is_some() {
                                            "Disable rule"
                                        } else {
                                            "Keep disabled"
                                        };
                                        if ui.button(label).clicked() {
                                            decision = Some((
                                                record,
                                                AgentRuleReviewDecision::KeepDisabled,
                                            ));
                                        }
                                    }
                                    if record.can_delete() && ui.button("Delete").clicked() {
                                        decision = Some((record, AgentRuleReviewDecision::Delete));
                                    }
                                };
                                if narrow {
                                    ui.menu_button("Actions", &mut actions);
                                } else {
                                    ui.horizontal_wrapped(actions);
                                }
                            });
                        });
                    });
                    row.col(|ui| {
                        ui.vertical(|ui| {
                            ui.add(
                                Label::new(RichText::new(record.id.as_str()).monospace())
                                    .truncate(),
                            )
                            .on_hover_text(record.id.as_str());
                            let kind = match &record.current.definition {
                                AgentRuleDefinition::BuiltInShell { .. } => "Built-in",
                                AgentRuleDefinition::Shell { .. } => "User",
                                AgentRuleDefinition::Legacy { .. } => "Legacy",
                            };
                            ui.add(
                                Label::new(
                                    RichText::new(format!(
                                        "{kind} · Revision {}",
                                        record.current.revision
                                    ))
                                    .weak(),
                                )
                                .truncate(),
                            );
                        });
                    });
                    row.col(|ui| {
                        ui.vertical(|ui| {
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
                                        RichText::new(text.as_str())
                                            .color(ui.visuals().error_fg_color),
                                    )
                                    .truncate(),
                                )
                                .on_hover_text(text);
                            }
                            if let Some(previous) = &record.previous {
                                let (state, detail) = match &previous.diagnostic {
                                    Some(diagnostic) => ("unresolved", escape_display(diagnostic)),
                                    None => (
                                        "remains enabled",
                                        describe_definition(&previous.definition),
                                    ),
                                };
                                ui.add(
                                    Label::new(
                                        RichText::new(format!(
                                            "Revision {} {state}",
                                            previous.revision
                                        ))
                                        .weak(),
                                    )
                                    .truncate(),
                                )
                                .on_hover_text(detail);
                            }
                        });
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
                        r#"if { $request.operation | is '"..."' } { permit --timeout 30s --equivalent-args }"#,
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
    fn delete_legacy_from_resizable_table() -> eyre::Result<()> {
        use cloud_terrastodon_shell::AgentApprovalStore;
        use eframe::egui::Event;
        use eframe::egui::Modifiers;
        use eframe::egui::PointerButton;
        let dir = tempfile::tempdir()?;
        std::fs::write(dir.path().join("command-rules.txt"), "legacy".repeat(400))?;
        let store = AgentApprovalStore::new(dir.path().into());
        let policy = store.load()?;
        let record = policy
            .rule_records()
            .iter()
            .find(|r| matches!(r.current.definition, AgentRuleDefinition::Legacy { .. }))
            .unwrap();
        let mut user = record.clone();
        user.id = "user-rule".parse()?;
        let expression = policy.shell_rules()[0].expression.clone();
        user.current.definition = AgentRuleDefinition::Shell {
            description: Some("Long user description".repeat(200)),
            expression: expression.clone(),
        };
        user.current.diagnostic = None;
        let records = [record.clone(), user];
        let ctx = Context::default();
        let frame = |events| {
            let mut action = None;
            let mut output = ctx.run_ui(
                RawInput {
                    events,
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1000., 350.))),
                    ..Default::default()
                },
                |ui| {
                    action = show_rule_reviews(ui, &records);
                },
            );
            output.textures_delta.clear();
            (output, action)
        };
        let label = |output: &eframe::egui::FullOutput, prefix: &str| {
            output
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    Shape::Text(t) if t.galley.text().starts_with(prefix) => {
                        let rect = Rect::from_min_size(t.pos, t.galley.size());
                        assert!(shape.clip_rect.contains(rect.center()), "{prefix}");
                        Some((rect, shape.clip_rect))
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("missing {prefix}"))
        };
        let (out, _) = frame(vec![]);
        let (id, _) = label(&out, "legacy-command");
        assert!(label(&out, "Legacy · Revision").0.top() > id.top());
        assert!(label(&out, "Legacy command rule").0.top() > label(&out, "Legacy rule:").0.top());
        assert!(
            label(&out, &escape_display(expression.as_str())).0.top()
                > label(&out, "Long user description").0.top()
        );
        let (delete, clip) = label(&out, "Delete");
        let button = |pos, pressed| Event::PointerButton {
            pos,
            pressed,
            button: PointerButton::Primary,
            modifiers: Modifiers::NONE,
        };
        let edge = Pos2::new(clip.right(), delete.center().y);
        let end = edge + Vec2::new(48., 0.);
        frame(vec![Event::PointerMoved(edge)]);
        frame(vec![button(edge, true)]);
        frame(vec![Event::PointerMoved(end)]);
        frame(vec![button(end, false)]);
        let (out, _) = frame(vec![]);
        assert!(label(&out, "legacy-command").0.left() > id.left() + 20.);
        let pos = label(&out, "Delete").0.center();
        frame(vec![Event::PointerMoved(pos), button(pos, true)]);
        let (selected, decision) = frame(vec![button(pos, false)]).1.unwrap();
        assert_eq!(decision, AgentRuleReviewDecision::Delete);
        assert!(
            store
                .delete_rule(&selected.id, selected.current.revision + 1)
                .is_err()
        );
        store.delete_rule(&selected.id, selected.current.revision)?;
        assert!(
            !store
                .load()?
                .rule_records()
                .iter()
                .any(|r| r.id == selected.id)
        );
        Ok(())
    }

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
