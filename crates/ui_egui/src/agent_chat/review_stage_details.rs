use crate::format_timestamp;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::TransitiveActionSubspaceSnapshot;
use cloud_terrastodon_shell::agent_chat::ChatReviewStage;
use eframe::egui::CollapsingHeader;
use eframe::egui::ComboBox;
use eframe::egui::Ui;
use teamy_tracing::gui::escape_display;

/// Display the recorded identities and effects, never re-resolve the command
/// from its display text. Argument aliases only change the presentation.
pub(super) fn show_stage_details(ui: &mut Ui, stage: &ChatReviewStage) {
    let review = &stage.review;
    if let Some(rule) = &review.stage.rule_change {
        ui.label(escape_display(&format!("Propose rule · {}", rule.as_str())));
    }
    if let Some(stale) = &review.evaluation.stale_permit {
        ui.colored_label(
            ui.visuals().warn_fg_color,
            escape_display(&stale.format_notice()),
        );
    } else if let Some(time) = review.evaluation.last_granted_at {
        ui.weak(format!("Last permitted at {}", format_timestamp(time)));
    }
    if let Some(identity) = &stage.identity {
        ui.weak(escape_display(&identity.to_string()));
    }
    for note in &review.stage.notes {
        ui.weak(escape_display(note));
    }
    if let Some(reason) = &review.evaluation.decision_reason {
        ui.weak(escape_display(reason));
    }
    if let Some(arguments) = &review.stage.presented_arguments {
        for (index, slot) in arguments.slots.iter().enumerate() {
            ui.horizontal_wrapped(|ui| {
                ui.weak(escape_display(&slot.path.join(".")));
                if slot.choices.len() > 1 {
                    let id = ui.make_persistent_id(("argument-presentation", index));
                    let mut selected = ui
                        .data(|data| data.get_temp::<usize>(id))
                        .unwrap_or_default();
                    let current = slot
                        .choices
                        .get(selected)
                        .map_or(&slot.display, |c| &c.label);
                    ComboBox::from_id_salt(id)
                        .selected_text(escape_display(current))
                        .show_ui(ui, |ui| {
                            for (i, choice) in slot.choices.iter().enumerate() {
                                let kind = if choice.is_canonical {
                                    "canonical"
                                } else {
                                    "alias"
                                };
                                let label = format!("{} ({kind})", choice.label);
                                ui.selectable_value(&mut selected, i, escape_display(&label));
                            }
                        })
                        .response
                        .on_hover_text(escape_display(&slot.canonical_value));
                    ui.data_mut(|data| data.insert_temp(id, selected));
                } else {
                    ui.monospace(escape_display(&slot.display))
                        .on_hover_text(escape_display(&slot.canonical_value));
                }
                if let Some(note) = &slot.unresolved_note {
                    ui.colored_label(ui.visuals().warn_fg_color, escape_display(note));
                }
            });
        }
    }
    let snapshot = &stage.effects;
    let effects = snapshot.transitive_effects();
    if !effects.is_empty() || !snapshot.children.is_empty() {
        let title = format!(
            "Action subspace · {} ({})",
            snapshot.subspace,
            format_effects(&effects)
        );
        CollapsingHeader::new(title)
            .default_open(!snapshot.children.is_empty())
            .show(ui, |ui| show_operation(ui, snapshot, 0));
    }
}

fn show_operation(ui: &mut Ui, node: &TransitiveActionSubspaceSnapshot, depth: usize) {
    let name = node
        .operation
        .rsplit("::")
        .next()
        .unwrap_or(&node.operation);
    ui.horizontal_wrapped(|ui| {
        ui.add_space(depth as f32 * 14.0);
        ui.monospace(escape_display(name))
            .on_hover_text(escape_display(&node.operation));
        ui.weak(format!(
            "{} · {}",
            node.subspace,
            format_effects(&node.direct_effects)
        ));
    });
    for child in &node.children {
        show_operation(ui, child, depth + 1);
    }
}

fn format_effects(effects: &[Effect]) -> String {
    if effects.is_empty() {
        return "pure".to_owned();
    }
    effects
        .iter()
        .map(|effect| match effect {
            Effect::Read => "Read",
            Effect::Write => "Write",
            Effect::Solicit => "Solicit",
        })
        .collect::<Vec<_>>()
        .join(", ")
}
