use crate::response_tooltip::ResponseTooltip;
use eframe::egui::Button;
use eframe::egui::Id;
use eframe::egui::Ui;
use eframe::egui::collapsing_header::CollapsingState;

/// The open and closed headers reachable in a reflected result on the last draw.
#[derive(Clone, Default)]
pub(crate) struct ReflectedTreeExpansion {
    pub show_types: bool,
    headers: Vec<(usize, Id, bool)>,
}

impl ReflectedTreeExpansion {
    pub fn begin(&mut self, ui: &mut Ui) -> (Option<usize>, Option<usize>) {
        let (expand, collapse) = self.levels();
        ui.horizontal(|ui| {
            let expand_clicked = ui
                .add_enabled(expand.is_some(), Button::new("+"))
                .tooltip_above("Expand one level")
                .clicked();
            let collapse_clicked = ui
                .add_enabled(collapse.is_some(), Button::new("-"))
                .tooltip_above("Collapse one level")
                .clicked();
            ui.checkbox(&mut self.show_types, "Show type names");
            let change = if expand_clicked {
                expand.map(|level| (level, true))
            } else if collapse_clicked {
                collapse.map(|level| (level, false))
            } else {
                None
            };
            if let Some((selected, open)) = change {
                for &(level, id, was_open) in &self.headers {
                    if level == selected
                        && was_open != open
                        && let Some(mut state) = CollapsingState::load(ui.ctx(), id)
                    {
                        state.set_open(open);
                        state.store(ui.ctx());
                    }
                }
                ui.ctx().request_repaint();
            }
        });
        self.headers.clear();
        (expand, collapse)
    }

    pub fn levels(&self) -> (Option<usize>, Option<usize>) {
        let expand = self
            .headers
            .iter()
            .filter(|(_, _, open)| !open)
            .map(|(level, _, _)| *level)
            .min();
        let collapse = self
            .headers
            .iter()
            .filter(|(_, _, open)| *open)
            .map(|(level, _, _)| *level)
            .max();
        (expand, collapse)
    }

    pub fn checkpoint(&self) -> usize {
        self.headers.len()
    }

    pub fn observe(&mut self, ui: &Ui, checkpoint: usize, level: usize, id: Id) {
        let open = CollapsingState::load(ui.ctx(), id).is_some_and(|state| state.is_open());
        if !open {
            // The body can still draw during a closing animation.
            self.headers.truncate(checkpoint);
        }
        self.headers.push((level, id, open));
    }
}
