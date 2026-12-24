use crate::reflected_table_row_details::ReflectedTableRowDetails;
use crate::reflected_value::ReflectedValue;
use crate::shell_tab_open::ShellTabOpen;
use crate::shell_theme_id::ShellThemeId;
use crate::shell_theme_resource::ShellThemeResource;
use crate::shell_theme_route::ShellThemeRoute;
use crate::shell_theme_row::ShellThemeRow;
use crate::shell_theme_section::ShellThemeSection;
use crate::ui_theme_colors::UiThemeColors;
use eframe::egui::Sense;
use eframe::egui::Stroke;
use eframe::egui::StrokeKind;
use eframe::egui::Ui;
use eframe::egui::Vec2;

/// Expandable row details for the shared `Themes` inventory table, showing quick
/// apply/fork actions, color swatches, and full reflected theme inspection.
pub struct ShellThemeRowDetails<'a> {
    pub resources: &'a [ShellThemeResource],
    pub fork_request: Option<ShellThemeId>,
    pub apply_global: Option<ShellThemeId>,
}

impl<'a> ShellThemeRowDetails<'a> {
    #[must_use]
    pub const fn new(resources: &'a [ShellThemeResource]) -> Self {
        Self {
            resources,
            fork_request: None,
            apply_global: None,
        }
    }
}

impl<'a: 'row, 'row, R: ShellThemeRoute> ReflectedTableRowDetails<'row, ShellTabOpen<R>>
    for ShellThemeRowDetails<'a>
{
    fn height(&self, _row: ReflectedValue<'row>) -> f32 {
        92.0
    }

    fn inspectable_value(&self, row: ReflectedValue<'row>) -> Option<ReflectedValue<'row>> {
        let entry = row.get::<ShellThemeRow>()?;
        self.resources
            .iter()
            .find(|theme| theme.id.as_str() == entry.id)
            .map(ReflectedValue::new)
            .or(Some(row))
    }

    fn show(
        &mut self,
        ui: &mut Ui,
        row: ReflectedValue<'row>,
        _height: f32,
    ) -> Option<ShellTabOpen<R>> {
        let entry = row.get::<ShellThemeRow>()?;
        let resource = self
            .resources
            .iter()
            .find(|theme| theme.id.as_str() == entry.id)?;
        let mut open = None;
        ui.horizontal_wrapped(|ui| {
            let link = ui.link("Open theme");
            if let Some(dest) = ShellTabOpen::from_navigation_response(&link, || {
                R::theme_detail_route(resource.id.clone(), ShellThemeSection::Overview)
            }) {
                open = Some(dest);
            }
            ui.separator();
            if ui.small_button("Apply globally").clicked() {
                self.apply_global = Some(resource.id.clone());
            }
            if ui.small_button("Fork custom copy").clicked() {
                self.fork_request = Some(resource.id.clone());
            }
        });
        ui.add_space(4.0);
        let p = resource.palette;
        let swatches = [
            ("Canvas", p.canvas),
            ("Chrome", p.chrome_bar),
            ("Sidebar", p.sidebar),
            ("Surface", p.surface),
            ("Accent", p.accent),
            ("Text", p.text),
            ("Keyword", p.syntax_keyword),
            ("Literal", p.syntax_literal),
            ("Function", p.syntax_function),
        ];
        ui.horizontal_wrapped(|ui| {
            for (label, color) in swatches {
                let (rect, response) =
                    ui.allocate_exact_size(Vec2::new(20.0, 16.0), Sense::hover());
                ui.painter().rect_filled(rect, 3.0, color.to_color32());
                ui.painter().rect_stroke(
                    rect,
                    3.0,
                    Stroke::new(1.0, UiThemeColors::subtle_border_color(ui.visuals())),
                    StrokeKind::Inside,
                );
                response.on_hover_text(format!("{label}: {color}"));
            }
        });
        open
    }
}
