use crate::portal_tab_open::PortalTabOpen;
use crate::reflected_shape_renderer::ReflectedShapeRenderer;
use crate::reflected_value::ReflectedValue;
use crate::reflected_value::ReflectedValueCloudExt;
use cloud_terrastodon_registry::RegisteredValuePresentation;
use cloud_terrastodon_ui_shell::reflected_table_semantics::ReflectedTableSemantics;
use cloud_terrastodon_ui_shell::reflected_value_presentation_descriptor::ReflectedValuePresentationDescriptor;
use eframe::egui::Id;
use eframe::egui::Ui;
use facet::Shape;
use jiff::Timestamp;

/// Cloud Terrastodon domain formatting, sorting, registry-backed custom value presentations,
/// shape links, and inspector tree behavior for `cloud_terrastodon_ui_shell::reflected_table::ReflectedTable`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct CloudReflectedTableSemantics;

impl ReflectedTableSemantics<PortalTabOpen> for CloudReflectedTableSemantics {
    fn table_text(&self, value: ReflectedValue<'_>) -> Option<String> {
        value.cloud_table_text()
    }

    fn custom_presentations_for_shape(
        &self,
        shape: &'static Shape,
    ) -> Vec<ReflectedValuePresentationDescriptor> {
        match RegisteredValuePresentation::for_shape(shape) {
            Ok(entries) => entries
                .iter()
                .map(|entry| ReflectedValuePresentationDescriptor {
                    id: entry.id,
                    label: entry.label,
                })
                .collect(),
            Err(error) => {
                tracing::warn!(%error, "Cannot read registered value presentations");
                Vec::new()
            }
        }
    }

    fn format_custom_presentation(
        &self,
        value: ReflectedValue<'_>,
        presentation_id: &str,
        now: Timestamp,
    ) -> Option<String> {
        let value = value.table_value()?;
        let entry = match RegisteredValuePresentation::find(value.peek().shape(), presentation_id) {
            Ok(Some(entry)) => entry,
            Ok(None) => return None,
            Err(error) => {
                tracing::warn!(%error, "Cannot resolve registered value presentation");
                return None;
            }
        };
        entry.format_peek(value.peek(), now)
    }

    fn table_sort_key(&self, value: ReflectedValue<'_>) -> (Option<i128>, String) {
        value.cloud_table_sort_key()
    }

    fn default_navigation(&self, value: ReflectedValue<'_>) -> Option<PortalTabOpen> {
        value.navigation_target().map(PortalTabOpen::Current)
    }

    fn shape_label(&self, value: ReflectedValue<'_>) -> Option<String> {
        ReflectedShapeRenderer::for_value(value)?.label(value)
    }

    fn shape_expanded_text(&self, value: ReflectedValue<'_>) -> Option<String> {
        ReflectedShapeRenderer::for_value(value)?.expanded_text(value)
    }

    fn show_shape_cell(
        &self,
        ui: &mut Ui,
        cell_id: Id,
        row: ReflectedValue<'_>,
        cell: ReflectedValue<'_>,
    ) -> Option<Option<PortalTabOpen>> {
        let renderer = ReflectedShapeRenderer::for_value(cell)?;
        Some(renderer.show(ui, cell_id, row, cell))
    }

    fn show_compound_inspector(&self, ui: &mut Ui, value: ReflectedValue<'_>) {
        value.show(ui);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reflected_table::ReflectedTable;
    use crate::reflected_table_column::ReflectedTableColumn;
    use cloud_terrastodon_azure::AzureResourceGroupId;
    use cloud_terrastodon_azure::Scope;
    use cloud_terrastodon_ui_shell::reflected_table_column_preference::ReflectedTableColumnPreference;
    use cloud_terrastodon_ui_shell::reflected_table_columns_state::ReflectedTableColumnsState;
    use cloud_terrastodon_ui_shell::reflected_value_presentation::ReflectedValuePresentation;
    use eframe::egui::Context;
    use eframe::egui::Event;
    use eframe::egui::Modifiers;
    use eframe::egui::PointerButton;
    use eframe::egui::Pos2;
    use eframe::egui::RawInput;
    use eframe::egui::Rect;
    use eframe::egui::Shape as EguiShape;
    use eframe::egui::Vec2;
    use facet::Facet;
    use std::collections::HashMap;

    #[derive(Facet)]
    struct ResourceGroupRow {
        id: AzureResourceGroupId,
    }

    #[test]
    fn registry_presentations_appear_in_manage_columns_format_cells_and_persist() -> eyre::Result<()>
    {
        let subscription = "00000000-0000-0000-0000-000000000007";
        let group_id = AzureResourceGroupId::try_new(subscription, "rg-presentations")?;
        let expected_arm_id = group_id.expanded_form();
        let rows = [ResourceGroupRow {
            id: group_id.clone(),
        }];
        let columns = [ReflectedTableColumn::new("Resource group", "id").with_width(320.0)];

        // 1. Verify registry discovery through CloudReflectedTableSemantics.
        let semantics = CloudReflectedTableSemantics;
        let descriptors = semantics.custom_presentations_for_shape(AzureResourceGroupId::SHAPE);
        assert!(
            descriptors
                .iter()
                .any(|d| d.id == "azure.resource_group.subscription_id"
                    && d.label == "Subscription ID"),
            "missing registered Subscription ID presentation: {descriptors:?}"
        );
        assert!(
            descriptors
                .iter()
                .any(|d| d.id == "azure.resource_group.arm_id" && d.label == "ARM resource ID"),
            "missing registered ARM resource ID presentation: {descriptors:?}"
        );

        let context = Context::default();
        let table_key = "registry-presentation-test";
        let table_id = Id::new(table_key);

        let draw = |events| {
            let mut output = context.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(720.0, 420.0))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    ReflectedTable::new(table_key, &columns)
                        .without_selection()
                        .show_explorable(ui, &rows, |row| Id::new(&row.id), &mut HashMap::new());
                },
            );
            output.textures_delta.clear();
            output
        };
        let texts_of = |output: &eframe::egui::FullOutput| -> Vec<String> {
            output
                .shapes
                .iter()
                .filter_map(|clipped| match &clipped.shape {
                    EguiShape::Text(text) => Some(text.galley.text().to_owned()),
                    _ => None,
                })
                .collect()
        };
        let click_label = |label: &str| {
            let frame = draw(vec![]);
            let pos = frame
                .shapes
                .iter()
                .find_map(|clipped| match &clipped.shape {
                    EguiShape::Text(text) if text.galley.text() == label => {
                        Some(text.visual_bounding_rect().center())
                    }
                    _ => None,
                })
                .unwrap_or_else(|| {
                    panic!("could not find label {label:?} in {:?}", texts_of(&frame))
                });
            for pressed in [true, false] {
                draw(vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ]);
            }
            draw(vec![])
        };

        // 2. Open Manage Columns popup and open the format dropdown to confirm registry options appear.
        let popup_frame = click_label("Columns");
        assert!(
            texts_of(&popup_frame).iter().any(|t| t == "Manage columns"),
            "{:?}",
            texts_of(&popup_frame)
        );
        let dropdown_frame = click_label("Auto");
        let dropdown_texts = texts_of(&dropdown_frame);
        assert!(
            dropdown_texts.iter().any(|t| t == "Subscription ID"),
            "Manage Columns dropdown should advertise registered Subscription ID presentation: {dropdown_texts:?}"
        );
        assert!(
            dropdown_texts.iter().any(|t| t == "ARM resource ID"),
            "Manage Columns dropdown should advertise registered ARM resource ID presentation: {dropdown_texts:?}"
        );

        // 3. Persist custom presentation, clear temp cache, and verify cell formats through registry.
        let persisted = ReflectedTableColumnsState {
            columns: vec![ReflectedTableColumnPreference {
                key: "id".to_owned(),
                visible: true,
                presentation: ReflectedValuePresentation::Custom(
                    "azure.resource_group.subscription_id".to_owned(),
                ),
            }],
        };
        ReflectedTableColumnsState::save(&context, table_id, &persisted);
        // Drop temp cache so reload must read persisted JSON.
        context.data_mut(|data| {
            data.remove::<ReflectedTableColumnsState>(Id::new((
                "reflected-table-columns-cache-v1",
                table_id,
            )));
        });
        assert_eq!(
            ReflectedTableColumnsState::load(&context, table_id),
            persisted
        );

        let sub_texts = texts_of(&draw(vec![]));
        assert!(
            sub_texts.iter().any(|t| t == subscription),
            "cell should format via registered Subscription ID presentation: {sub_texts:?}"
        );

        // 4. Switch to ARM resource ID presentation and verify formatting updates.
        ReflectedTableColumnsState::save(
            &context,
            table_id,
            &ReflectedTableColumnsState {
                columns: vec![ReflectedTableColumnPreference {
                    key: "id".to_owned(),
                    visible: true,
                    presentation: ReflectedValuePresentation::Custom(
                        "azure.resource_group.arm_id".to_owned(),
                    ),
                }],
            },
        );
        let arm_texts = texts_of(&draw(vec![]));
        assert!(
            arm_texts.iter().any(|t| t == &expected_arm_id),
            "cell should format via registered ARM resource ID presentation: {arm_texts:?}"
        );
        Ok(())
    }
}
