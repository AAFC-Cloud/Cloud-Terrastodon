use eframe::egui::Button;
use eframe::egui::Id;
use eframe::egui::Ui;
use eframe::egui::Vec2;

/// The selected sort key and direction of an inventory table.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct ReflectedTableSort {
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
        self.show_header_sized(ui, label, column, sort_id, Vec2::ZERO);
    }

    pub fn show_column_header(&mut self, ui: &mut Ui, label: &str, column: usize, sort_id: Id) {
        let size = ui.available_size();
        self.show_header_sized(ui, label, column, sort_id, size);
    }

    fn show_header_sized(
        &mut self,
        ui: &mut Ui,
        label: &str,
        column: usize,
        sort_id: Id,
        size: Vec2,
    ) {
        let title = format!("{label} {}", self.indicator(column));
        let response = ui
            .add(Button::new(title).frame(false).truncate().min_size(size))
            .on_hover_text("Left-click to sort from the start. Right-click to sort from the end.");
        let from_right = response.secondary_clicked();
        if response.clicked() || from_right {
            self.select(column, from_right);
            ui.data_mut(|data| data.insert_temp(sort_id, *self));
            ui.ctx().request_repaint();
        }
    }

    fn select(&mut self, column: usize, from_right: bool) {
        self.descending =
            self.column == column && self.from_right == from_right && !self.descending;
        self.column = column;
        self.from_right = from_right;
    }

    fn indicator(self, column: usize) -> &'static str {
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

    pub fn text_key(self, text: &str) -> String {
        let text = text.to_lowercase();
        if self.from_right {
            text.chars().rev().collect()
        } else {
            text
        }
    }
}
