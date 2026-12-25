use crate::portal_tab_open::PortalTabOpen;
use crate::portal_tab_target::PortalTabTarget;
use cloud_terrastodon_ui_shell::shell_icon::ShellIcon;
use cloud_terrastodon_ui_shell::shell_resource_header::ShellResourceHeader;
use eframe::egui::ImageSource;
use eframe::egui::Ui;

/// Link to the inventory from the resource icon and type label using the shared
/// [`ShellResourceHeader`] banner.
pub(crate) fn resource_detail_header(
    ui: &mut Ui,
    name: &str,
    resource_type: &str,
    inventory_title: &str,
    icon: ImageSource<'static>,
    inventory: &PortalTabTarget,
) -> Option<PortalTabOpen> {
    ShellResourceHeader::new(ShellIcon::from_image(icon), name, resource_type)
        .with_parent(inventory_title, inventory.clone())
        .show(ui, |_| {})
        .map(PortalTabOpen::from_shell)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::icons::page_icon;
    use crate::portal_page::PortalPage;
    use eframe::egui::Context;
    use eframe::egui::Event;
    use eframe::egui::Modifiers;
    use eframe::egui::PointerButton;
    use eframe::egui::Pos2;
    use eframe::egui::RawInput;
    use eframe::egui::Rect;
    use eframe::egui::Shape;
    use eframe::egui::Vec2;

    #[test]
    fn resource_detail_header_renders_via_shell_resource_header_and_navigates_to_parent() {
        let ctx = Context::default();
        let inventory = PortalTabTarget::Page(PortalPage::ResourceGroups);
        let draw = |events| {
            let mut open = None;
            let mut output = ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(640.0, 140.0))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    open = resource_detail_header(
                        ui,
                        "rg-demo",
                        "Resource group",
                        "Resource groups",
                        page_icon(PortalPage::ResourceGroups),
                        &inventory,
                    );
                },
            );
            output.textures_delta.clear();
            (output, open)
        };

        let (frame, open) = draw(vec![]);
        assert!(open.is_none());
        let subtitle_pos = frame
            .shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                Shape::Text(text) if text.galley.text() == "Resource group" => {
                    Some(text.visual_bounding_rect().center())
                }
                _ => None,
            })
            .expect("subtitle link in ShellResourceHeader");
        assert!(frame.shapes.iter().any(|clipped| matches!(
            &clipped.shape,
            Shape::Text(text) if text.galley.text() == "rg-demo"
        )));

        draw(vec![
            Event::PointerMoved(subtitle_pos),
            Event::PointerButton {
                pos: subtitle_pos,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            },
        ]);
        let (_, clicked) = draw(vec![
            Event::PointerMoved(subtitle_pos),
            Event::PointerButton {
                pos: subtitle_pos,
                button: PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            },
        ]);
        assert_eq!(clicked, Some(PortalTabOpen::Current(inventory)));
    }
}
