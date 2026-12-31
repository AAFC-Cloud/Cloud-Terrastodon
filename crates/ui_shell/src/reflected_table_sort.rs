use crate::response_tooltip::ResponseTooltip;
use eframe::egui::Button;
use eframe::egui::Id;
use eframe::egui::Ui;
use eframe::egui::Vec2;

/// The selected sort key and direction of an inventory table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReflectedTableSort {
    pub column: usize,
    pub descending: bool,
    pub from_right: bool,
}

impl ReflectedTableSort {
    pub const INITIAL: Self = Self {
        column: 0,
        descending: false,
        from_right: false,
    };

    /// Keep the source order until the user selects a column.
    pub const UNSORTED: Self = Self {
        column: usize::MAX,
        ..Self::INITIAL
    };

    pub fn show_header(&mut self, ui: &mut Ui, label: &str, column: usize, sort_id: Id) {
        self.show_header_sized(ui, label, column, sort_id, Vec2::ZERO, None);
    }

    pub fn show_column_header(&mut self, ui: &mut Ui, label: &str, column: usize, sort_id: Id) {
        self.show_column_header_with_hint(ui, label, column, sort_id, None);
    }

    pub fn show_column_header_with_hint(
        &mut self,
        ui: &mut Ui,
        label: &str,
        column: usize,
        sort_id: Id,
        hint: Option<&str>,
    ) {
        self.show_header_sized(ui, label, column, sort_id, ui.available_size(), hint);
    }

    fn show_header_sized(
        &mut self,
        ui: &mut Ui,
        label: &str,
        column: usize,
        sort_id: Id,
        size: Vec2,
        hint: Option<&str>,
    ) {
        let title = format!("{label} {}", self.indicator(column));
        let response = ui
            .add(Button::new(title).frame(false).truncate().min_size(size))
            .tooltip_ui_above(|ui| {
                if let Some(hint) = hint {
                    ui.label(hint);
                    ui.separator();
                }
                ui.label("Left-click to sort from the start. Right-click to sort from the end.");
            });
        let from_right = response.secondary_clicked();
        if response.clicked() || from_right {
            self.select(column, from_right);
            ui.data_mut(|data| data.insert_temp(sort_id, *self));
            ui.ctx().request_repaint();
        }
    }

    pub fn select(&mut self, column: usize, from_right: bool) {
        self.descending =
            self.column == column && self.from_right == from_right && !self.descending;
        self.column = column;
        self.from_right = from_right;
    }

    #[must_use]
    pub fn indicator(self, column: usize) -> &'static str {
        if self.column != column {
            return "↕";
        }
        match (self.from_right, self.descending) {
            (false, false) => "↑",
            (false, true) => "↓",
            (true, false) => "←↑",
            (true, true) => "←↓",
        }
    }

    #[must_use]
    pub fn text_key(self, text: &str) -> String {
        let text = text.to_lowercase();
        if self.from_right {
            text.chars().rev().collect()
        } else {
            text
        }
    }
}
