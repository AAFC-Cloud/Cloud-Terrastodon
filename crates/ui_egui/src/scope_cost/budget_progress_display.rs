use crate::reflected_value::ReflectedValue;
use eframe::egui::Align;
use eframe::egui::Color32;
use eframe::egui::CornerRadius;
use eframe::egui::Layout;
use eframe::egui::Rect;
use eframe::egui::RichText;
use eframe::egui::Sense;
use eframe::egui::Stroke;
use eframe::egui::Ui;
use eframe::egui::Vec2;
use facet::Facet;

/// Budget utilization percentage paired with optional forecast percentage for
/// numeric sorting and micro-bar rendering in the Budgets table.
#[derive(Clone, Debug, PartialEq, Facet)]
pub(crate) struct BudgetProgressDisplay {
    pub percent_used: Option<f64>,
    pub percent_forecasted: Option<f64>,
}

impl BudgetProgressDisplay {
    #[must_use]
    pub fn formatted(&self) -> String {
        match self.percent_used {
            Some(percent) if percent.is_finite() => format!("{percent:.1}%"),
            _ => "—".to_owned(),
        }
    }

    /// Quantized basis points so `ReflectedTable` sorts utilization numerically.
    #[must_use]
    pub fn sort_basis_points(&self) -> Option<i128> {
        let percent = self.percent_used?;
        percent
            .is_finite()
            .then_some((percent * 100.0).round() as i128)
    }

    /// Render a compact Tufte-minimal progress bar with aligned percentage label.
    pub fn render_cell(ui: &mut Ui, cell: ReflectedValue<'_>) {
        let Some(progress) = cell.get::<Self>() else {
            return;
        };
        let Some(percent) = progress.percent_used.filter(|value| value.is_finite()) else {
            ui.weak("—");
            return;
        };
        let dark = ui.visuals().dark_mode;
        let fill = if percent >= 100.0 {
            if dark {
                Color32::from_rgb(232, 93, 93)
            } else {
                Color32::from_rgb(197, 15, 31)
            }
        } else if percent >= 80.0 {
            if dark {
                Color32::from_rgb(240, 173, 78)
            } else {
                Color32::from_rgb(193, 108, 0)
            }
        } else if dark {
            Color32::from_rgb(56, 168, 232)
        } else {
            Color32::from_rgb(0, 120, 212)
        };
        let track = if dark {
            Color32::from_gray(58)
        } else {
            Color32::from_gray(225)
        };

        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            let bar_width = (ui.available_width() - 52.0).clamp(32.0, 96.0);
            let (rect, _) = ui.allocate_exact_size(Vec2::new(bar_width, 8.0), Sense::hover());
            let painter = ui.painter();
            painter.rect_filled(rect, CornerRadius::same(3), track);
            let ratio = (percent / 100.0).clamp(0.0, 1.0) as f32;
            if ratio > 0.0 {
                let filled = Rect::from_min_size(
                    rect.min,
                    Vec2::new((rect.width() * ratio).max(2.0), rect.height()),
                );
                painter.rect_filled(filled, CornerRadius::same(3), fill);
            }
            if let Some(forecast) = progress
                .percent_forecasted
                .filter(|value| value.is_finite())
            {
                let marker_ratio = (forecast / 100.0).clamp(0.0, 1.0) as f32;
                let marker_x = rect.left() + rect.width() * marker_ratio;
                let marker_color = if forecast >= 100.0 {
                    if dark {
                        Color32::from_rgb(240, 173, 78)
                    } else {
                        Color32::from_rgb(197, 15, 31)
                    }
                } else {
                    ui.visuals().text_color()
                };
                painter.vline(
                    marker_x,
                    (rect.top() - 2.0)..=(rect.bottom() + 2.0),
                    Stroke::new(1.5, marker_color),
                );
            }
            ui.label(RichText::new(format!("{percent:.1}%")).monospace());
        });
    }
}
