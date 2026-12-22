use crate::portal_page::PortalPage;
use crate::portal_tab_open::PortalTabOpen;
use crate::portal_tab_target::PortalTabTarget;
use crate::response_tooltip::ResponseTooltip;
use cloud_terrastodon_shell::AgentApprovalPolicy;
use cloud_terrastodon_shell::CommandProfileId;
use eframe::egui::Align;
use eframe::egui::ComboBox;
use eframe::egui::Layout;
use eframe::egui::TextStyle;
use eframe::egui::Ui;
use eframe::egui::vec2;

/// Pick a pinned profile or follow the default. The management link never
/// changes a selection, even if the previously pinned name is unavailable.
pub(crate) fn show_rule_profile_picker(
    ui: &mut Ui,
    policy: &AgentApprovalPolicy,
    selected: &mut CommandProfileId,
) -> Option<PortalTabOpen> {
    let profiles = match policy.profile_ids() {
        Ok(profiles) => profiles,
        Err(error) => {
            ui.colored_label(ui.visuals().error_fg_color, format!("{error:#}"));
            return None;
        }
    };
    let follows = format!("Follow default · {}", policy.active_profile_id());
    let label = if selected.follows_active() {
        follows.clone()
    } else {
        selected.to_string()
    };
    let mut manage = None;
    // ComboBox starts a nested horizontal layout. Reserve the caption and the
    // button together so a wrapping toolbar can move both to the next row.
    let caption_width = ui
        .painter()
        .layout_no_wrap(
            "Profile".to_owned(),
            TextStyle::Body.resolve(ui.style()),
            ui.visuals().text_color(),
        )
        .size()
        .x
        + ui.spacing().item_spacing.x;
    let button_width = 170.0;
    let width = ui.available_width().min(caption_width + button_width);
    ui.allocate_ui_with_layout(
        vec2(width, ui.spacing().interact_size.y),
        Layout::left_to_right(Align::Center),
        |ui| {
            if width >= caption_width + button_width {
                ui.label("Profile");
            }
            ComboBox::from_id_salt("rule-profile")
                .selected_text(&label)
                .truncate()
                .width(ui.available_width())
                .show_ui(ui, |ui| {
                    ui.selectable_value(selected, CommandProfileId::default(), follows);
                    for id in profiles {
                        let name = id.to_string();
                        ui.selectable_value(selected, id, name);
                    }
                    ui.separator();
                    manage = PortalTabOpen::from_response(&ui.button("Manage profiles…"), || {
                        PortalTabTarget::Page(PortalPage::AgentChatTools)
                    });
                    if manage.is_some() {
                        ui.close();
                    }
                })
                .response
                .tooltip_above(format!(
                    "Profile · {label}\nControls execution and sharing of future tool results"
                ));
        },
    );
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
            let mut manage = None;
            let mut output = ctx.run_ui(
                RawInput {
                    events,
                    ..Default::default()
                },
                |ui| {
                    ui.horizontal(|ui| {
                        manage = show_rule_profile_picker(ui, &policy, selected).or(manage.take());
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
        assert!(click(&mut selected, "Follow default · default").is_none());
        assert!(click(&mut selected, "local").is_none());
        assert_eq!(selected, local);
        assert!(click(&mut selected, "local").is_none());
        assert_eq!(
            click(&mut selected, "Manage profiles…"),
            Some(PortalTabOpen::Current(PortalTabTarget::Page(
                PortalPage::AgentChatTools
            )))
        );
        assert_eq!(selected, local);
        assert_eq!(store.load()?.active_profile_id(), &CommandProfileId::base());
        Ok(())
    }
}
