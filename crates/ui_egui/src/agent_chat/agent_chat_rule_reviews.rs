use super::agent_command_rule_description::describe_rule;
use crate::inventory_table::show_inventory_table;
use cloud_terrastodon_shell::AgentRuleDefinition;
use cloud_terrastodon_shell::AgentRuleRecord;
use cloud_terrastodon_shell::AgentRuleState;
use eframe::egui::Label;
use eframe::egui::RichText;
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
    show_inventory_table(ui, |table| {
        table
            .id_salt("agent-rule-reviews")
            .column(Column::initial(235.0).clip(true))
            .column(Column::remainder().clip(true))
            .column(Column::initial(180.0).clip(true))
            .max_scroll_height(260.0)
            .header(28.0, |mut header| {
                for label in ["Rule ID", "Revision and decision", "Review"] {
                    header.col(|ui| {
                        ui.label(label);
                    });
                }
            })
            .body(|body| {
                body.rows(58.0, ordered.len(), |mut row| {
                    let record = ordered[row.index()];
                    row.col(|ui| {
                        ui.add(
                            Label::new(RichText::new(record.id.as_str()).monospace()).truncate(),
                        )
                        .on_hover_text(record.id.as_str());
                        ui.weak(format!("Revision {}", record.current.revision));
                    });
                    row.col(|ui| {
                        let description = describe_definition(&record.current.definition);
                        ui.add(Label::new(description.as_str()).truncate())
                            .on_hover_text(description);
                        if let Some(diagnostic) = &record.current.diagnostic {
                            ui.add(Label::new(escape_display(diagnostic)).truncate())
                                .on_hover_text(escape_display(diagnostic));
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
                    row.col(|ui| {
                        let state = record.current.state.label();
                        if record.current.diagnostic.is_some() {
                            ui.weak(format!("{state} · unresolved"));
                        } else {
                            ui.weak(state);
                        }
                        ui.push_id(record.id.as_str(), |ui| {
                            ui.horizontal(|ui| {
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
                            });
                        });
                    });
                });
            });
    });
    decision
}

fn describe_definition(definition: &AgentRuleDefinition) -> String {
    match definition {
        AgentRuleDefinition::BuiltIn(rule) => rule.description().to_owned(),
        AgentRuleDefinition::Command(rule) => {
            escape_display(&format!("{} · {}", rule.command(), describe_rule(rule),))
        }
    }
}
