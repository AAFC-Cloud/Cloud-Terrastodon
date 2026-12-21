use cloud_terrastodon_shell::AgentApprovalPolicy;
use cloud_terrastodon_shell::CommandProfileId;
use eframe::egui::ComboBox;
use eframe::egui::Ui;

/// Pick a pinned profile or follow the default. The management link never
/// changes a selection, even if the previously pinned name is unavailable.
pub(crate) fn show_rule_profile_picker(
    ui: &mut Ui,
    policy: &AgentApprovalPolicy,
    selected: &mut CommandProfileId,
) -> bool {
    let profiles = match policy.profile_ids() {
        Ok(profiles) => profiles,
        Err(error) => {
            ui.colored_label(ui.visuals().error_fg_color, format!("{error:#}"));
            return false;
        }
    };
    let follows = format!("Follow default · {}", policy.active_profile_id());
    let label = if selected.follows_active() {
        follows.clone()
    } else {
        selected.to_string()
    };
    let mut manage = false;
    ui.label("Profile");
    ComboBox::from_id_salt("rule-profile")
        .selected_text(label)
        .width(170.0)
        .show_ui(ui, |ui| {
            ui.selectable_value(selected, CommandProfileId::default(), follows);
            for id in profiles {
                let name = id.to_string();
                ui.selectable_value(selected, id, name);
            }
            ui.separator();
            if ui.button("Manage profiles…").clicked() {
                manage = true;
                ui.close();
            }
        })
        .response
        .on_hover_text("Controls execution and sharing of future tool results");
    manage
}

#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_shell::AgentApprovalStore;
    use eframe::egui::Context;
    use eframe::egui::Event;
    use eframe::egui::Modifiers;
    use eframe::egui::PointerButton;
    use eframe::egui::RawInput;
    use eframe::egui::Shape;
    use eyre::Result;

    #[test]
    fn picker_pins_a_profile_and_manage_preserves_that_choice() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = AgentApprovalStore::new(dir.path().into());
        let local = CommandProfileId::new("local")?;
        let policy = store.create_profile(local.clone(), None)?;
        let ctx = Context::default();
        ctx.global_style_mut(|style| style.animation_time = 0.);
        let frame = |selected: &mut CommandProfileId, events| {
            let mut manage = false;
            let mut output = ctx.run_ui(
                RawInput {
                    events,
                    ..Default::default()
                },
                |ui| {
                    ui.horizontal(|ui| {
                        manage |= show_rule_profile_picker(ui, &policy, selected);
                    });
                },
            );
            output.textures_delta.clear();
            (output, manage)
        };
        let click = |selected: &mut CommandProfileId, label: &str| {
            frame(selected, vec![]);
            let (output, _) = frame(selected, vec![]);
            let pos = output
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    Shape::Text(text) if text.galley.text() == label => {
                        let center = text.visual_bounding_rect().center();
                        shape.clip_rect.contains(center).then_some(center)
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("Missing {label}"));
            let button = |pressed| Event::PointerButton {
                pos,
                pressed,
                button: PointerButton::Primary,
                modifiers: Modifiers::NONE,
            };
            frame(selected, vec![Event::PointerMoved(pos), button(true)]);
            frame(selected, vec![button(false)]).1
        };
        let mut selected = CommandProfileId::default();
        assert!(!click(&mut selected, "Follow default · default"));
        assert!(!click(&mut selected, "local"));
        assert_eq!(selected, local);
        assert!(!click(&mut selected, "local"));
        assert!(click(&mut selected, "Manage profiles…"));
        assert_eq!(selected, local);
        assert_eq!(store.load()?.active_profile_id(), &CommandProfileId::base());
        Ok(())
    }
}
