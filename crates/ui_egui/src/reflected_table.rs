use crate::portal_tab_open::PortalTabOpen;

/// Cloud Terrastodon's reflected inventory table backed by `cloud_terrastodon_ui_shell`.
pub(crate) type ReflectedTable<'a> =
    cloud_terrastodon_ui_shell::reflected_table::ReflectedTable<'a, PortalTabOpen>;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::portal_tab_target::PortalTabTarget;
    use crate::reflected_table_column::ReflectedTableColumn;
    use cloud_terrastodon_azure::AzureResourceGroupId;
    use eframe::egui::Context;
    use eframe::egui::Event;
    use eframe::egui::Id;
    use eframe::egui::Modifiers;
    use eframe::egui::PointerButton;
    use eframe::egui::Pos2;
    use eframe::egui::RawInput;
    use eframe::egui::Rect;
    use eframe::egui::Shape;
    use eframe::egui::Vec2;
    use facet::Facet;
    use std::collections::HashMap;

    #[test]
    fn modified_clicking_a_typed_cell_opens_its_destination_in_the_background() -> eyre::Result<()>
    {
        #[derive(Facet)]
        struct ResourceRow {
            name: &'static str,
            id: AzureResourceGroupId,
        }

        let row = ResourceRow {
            name: "Example resource group",
            id: AzureResourceGroupId::try_new(
                "00000000-0000-0000-0000-000000000001",
                "example-group",
            )?,
        };
        let context = Context::default();
        let columns = [ReflectedTableColumn::new("Name", "name").with_link("id")];
        let table = ReflectedTable::new("linked-resources", &columns);
        let mut checked = HashMap::new();
        let mut draw = |events| {
            let mut destination = None;
            let mut output = context.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(480.0, 240.0))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    destination = table.show(ui, [&row], |row| Id::new(&row.id), &mut checked);
                },
            );
            output.textures_delta.clear();
            (output, destination)
        };
        let (frame, _) = draw(vec![]);
        let pos = frame
            .shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                Shape::Text(shape) if shape.galley.text() == row.name => {
                    Some(shape.visual_bounding_rect().center())
                }
                _ => None,
            })
            .unwrap();
        for (button, modifiers) in [
            (PointerButton::Middle, Modifiers::NONE),
            (PointerButton::Primary, Modifiers::CTRL),
            (PointerButton::Primary, Modifiers::COMMAND),
        ] {
            let click = |pressed| {
                vec![
                    Event::ModifiersChanged(modifiers),
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button,
                        pressed,
                        modifiers,
                    },
                ]
            };
            draw(click(true));
            let (_, destination) = draw(click(false));
            assert_eq!(
                destination,
                Some(PortalTabOpen::Background(PortalTabTarget::ResourceGroup(
                    row.id.clone()
                )))
            );
        }
        assert!(checked.is_empty());
        Ok(())
    }
}
