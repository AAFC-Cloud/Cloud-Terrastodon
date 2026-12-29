use eframe::egui::Checkbox;
use eframe::egui::CornerRadius;
use eframe::egui::IntoAtoms;
use eframe::egui::Response;
use eframe::egui::Ui;
use eframe::egui::Widget;

/// A crisp square checkbox that caps its box corner radius regardless of the active
/// shell theme's [`crate::shell_theme_geometry::ShellThemeGeometry::widget_corner_radius`].
///
/// Standard `egui::Checkbox` draws a `14 × 14` px icon box using `visuals.widgets.*.corner_radius`.
/// When a shell theme rounds buttons and cards to `6` px or more, that box collapses into a circle
/// that looks like a radio button. `ShellCheckbox` temporarily clamps the corner radius for the
/// checkbox draw only and restores the surrounding `Ui` visuals immediately afterward.
#[must_use = "Add a ShellCheckbox to a Ui with `ui.add(checkbox)`"]
pub struct ShellCheckbox<'a> {
    inner: Checkbox<'a>,
}

impl<'a> ShellCheckbox<'a> {
    /// Maximum corner radius (in logical pixels) applied to the checkbox box.
    pub const MAX_CORNER_RADIUS: u8 = 2;

    /// Create a square checkbox with a text or atom label.
    pub fn new(checked: &'a mut bool, atoms: impl IntoAtoms<'a>) -> Self {
        Self {
            inner: Checkbox::new(checked, atoms),
        }
    }

    /// Create a square checkbox without a label (for example, in table selection columns).
    pub fn without_text(checked: &'a mut bool) -> Self {
        Self {
            inner: Checkbox::without_text(checked),
        }
    }

    /// Display an indeterminate state (horizontal dash) while preserving toggle click behavior.
    #[inline]
    pub fn indeterminate(mut self, indeterminate: bool) -> Self {
        self.inner = self.inner.indeterminate(indeterminate);
        self
    }
}

impl Widget for ShellCheckbox<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let widgets = &mut ui.style_mut().visuals.widgets;
        let saved = [
            widgets.noninteractive.corner_radius,
            widgets.inactive.corner_radius,
            widgets.hovered.corner_radius,
            widgets.active.corner_radius,
            widgets.open.corner_radius,
        ];
        widgets.noninteractive.corner_radius = cap_corner_radius(saved[0], Self::MAX_CORNER_RADIUS);
        widgets.inactive.corner_radius = cap_corner_radius(saved[1], Self::MAX_CORNER_RADIUS);
        widgets.hovered.corner_radius = cap_corner_radius(saved[2], Self::MAX_CORNER_RADIUS);
        widgets.active.corner_radius = cap_corner_radius(saved[3], Self::MAX_CORNER_RADIUS);
        widgets.open.corner_radius = cap_corner_radius(saved[4], Self::MAX_CORNER_RADIUS);

        let response = self.inner.ui(ui);

        let widgets = &mut ui.style_mut().visuals.widgets;
        widgets.noninteractive.corner_radius = saved[0];
        widgets.inactive.corner_radius = saved[1];
        widgets.hovered.corner_radius = saved[2];
        widgets.active.corner_radius = saved[3];
        widgets.open.corner_radius = saved[4];

        response
    }
}

const fn cap_corner_radius(radius: CornerRadius, max: u8) -> CornerRadius {
    CornerRadius {
        nw: if radius.nw > max { max } else { radius.nw },
        ne: if radius.ne > max { max } else { radius.ne },
        sw: if radius.sw > max { max } else { radius.sw },
        se: if radius.se > max { max } else { radius.se },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell_theme_resource::ShellThemeResource;
    use eframe::egui::Button;
    use eframe::egui::Context;
    use eframe::egui::Pos2;
    use eframe::egui::RawInput;
    use eframe::egui::Rect;
    use eframe::egui::Shape;
    use eframe::egui::Vec2;

    #[test]
    fn checkbox_caps_corner_radius_for_rounded_themes_and_restores_visuals() {
        for (theme_radius, expected_checkbox_radius) in [(6u8, 2u8), (14u8, 2u8), (1u8, 1u8)] {
            let mut theme = ShellThemeResource::azure_dark();
            theme.geometry.widget_corner_radius = theme_radius;
            let ctx = Context::default();
            ctx.set_visuals(theme.to_visuals());

            let mut checked = true;
            let mut checkbox_rect = Rect::NOTHING;
            let mut button_rect = Rect::NOTHING;
            let mut output = ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(320.0, 120.0))),
                    ..Default::default()
                },
                |ui| {
                    ui.horizontal(|ui| {
                        checkbox_rect = ui.add(ShellCheckbox::without_text(&mut checked)).rect;
                        button_rect = ui.add(Button::new("Rounded button")).rect;
                    });
                },
            );
            output.textures_delta.clear();

            let checkbox_box = output
                .shapes
                .iter()
                .find_map(|clipped| match &clipped.shape {
                    Shape::Rect(rect)
                        if checkbox_rect.contains(rect.rect.center())
                            && rect.rect.width() >= 10.0
                            && rect.rect.width() <= 20.0
                            && rect.rect.height() >= 10.0
                            && rect.rect.height() <= 20.0
                            && (rect.fill != eframe::egui::Color32::TRANSPARENT
                                || rect.stroke.width > 0.0) =>
                    {
                        Some(rect.corner_radius)
                    }
                    _ => None,
                })
                .expect("checkbox icon rect should be painted");
            assert_eq!(
                checkbox_box,
                CornerRadius::same(expected_checkbox_radius),
                "checkbox corner radius for theme radius {theme_radius}"
            );
            assert!(
                checkbox_box.nw <= 3
                    && checkbox_box.ne <= 3
                    && checkbox_box.sw <= 3
                    && checkbox_box.se <= 3
            );

            let button_box = output
                .shapes
                .iter()
                .find_map(|clipped| match &clipped.shape {
                    Shape::Rect(rect)
                        if button_rect.contains(rect.rect.center()) && rect.rect.width() > 30.0 =>
                    {
                        Some(rect.corner_radius)
                    }
                    _ => None,
                })
                .expect("surrounding button rect should be painted");
            assert_eq!(
                button_box,
                CornerRadius::same(theme_radius),
                "surrounding button must retain theme widget_corner_radius={theme_radius}"
            );
        }
    }
}
