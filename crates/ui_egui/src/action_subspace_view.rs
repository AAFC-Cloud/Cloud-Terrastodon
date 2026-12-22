use crate::response_tooltip::ResponseTooltip;
use cloud_terrastodon_registry::Effect;
use cloud_terrastodon_registry::TransitiveActionSubspaceSnapshot;
use eframe::egui::CollapsingHeader;
use eframe::egui::Ui;
use teamy_tracing::gui::escape_display;

/// Render the same reviewed action tree in both chat and notebook approvals.
pub(crate) fn show_action_subspace(ui: &mut Ui, snapshot: &TransitiveActionSubspaceSnapshot) {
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
    // Keep the receiver next to the method. The tooltip has the complete path.
    let name = node
        .operation
        .rmatch_indices("::")
        .nth(usize::from(depth > 0))
        .map_or(node.operation.as_str(), |(index, _)| {
            &node.operation[index + 2..]
        });
    ui.horizontal_wrapped(|ui| {
        ui.add_space(depth as f32 * 14.0);
        ui.monospace(escape_display(name))
            .tooltip_above(escape_display(&node.operation));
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
