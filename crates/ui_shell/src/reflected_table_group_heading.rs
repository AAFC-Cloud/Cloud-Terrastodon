use crate::reflected_table_group::ReflectedTableGroup;
use crate::response_tooltip::ResponseTooltip;
use crate::table_row_background::TableRowBackground;
use eframe::egui::Align;
use eframe::egui::Button;
use eframe::egui::Id;
use eframe::egui::Layout;
use eframe::egui::RichText;
use eframe::egui::Ui;
use eframe::egui::Vec2;
use egui_extras::TableRow;
use std::ops::Range;

/// The header row and visible descendants for one group in a reflected table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReflectedTableGroupHeading {
    pub group: ReflectedTableGroup,
    pub display_index: usize,
    pub visible_rows: Range<usize>,
    pub count: usize,
    pub expanded: bool,
}

impl ReflectedTableGroupHeading {
    #[must_use]
    pub fn expansion_id(table_id: Id, group_id: Id) -> Id {
        table_id.with(("group-expansion", group_id))
    }

    pub fn show(
        &self,
        row: &mut TableRow<'_, '_>,
        background: &TableRowBackground,
        table_id: Id,
        selection_enabled: bool,
        check: impl FnOnce(&mut Ui) -> bool,
    ) -> bool {
        let id = Self::expansion_id(table_id, self.group.id);
        let mut toggled = false;
        background.first_cell(row, |ui| {
            let mut heading =
                background.spanning_ui(ui, id, Layout::left_to_right(Align::Center), Vec2::ZERO);
            let selected = selection_enabled && check(&mut heading);
            toggled = self.show_toggle(&mut heading, id);
            selected
        });
        toggled
    }

    fn show_toggle(&self, ui: &mut Ui, id: Id) -> bool {
        let (arrow, action) = if self.expanded {
            ("▾", "Collapse")
        } else {
            ("▸", "Expand")
        };
        let label = format!("{} ({})", self.group.label, self.count);
        let button = Button::new(RichText::new(format!("{arrow} {label}")).strong())
            .frame(false)
            .truncate();
        let clicked = ui
            .add(button)
            .tooltip_above(format!("{action} {label}"))
            .clicked();
        if clicked {
            ui.data_mut(|data| data.insert_temp(id, !self.expanded));
            ui.ctx().request_repaint();
        }
        clicked
    }
}
