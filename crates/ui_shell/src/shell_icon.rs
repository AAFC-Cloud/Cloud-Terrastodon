use eframe::egui::Align2;
use eframe::egui::Color32;
use eframe::egui::FontId;
use eframe::egui::Image;
use eframe::egui::ImageSource;
use eframe::egui::Painter;
use eframe::egui::Rect;
use eframe::egui::Response;
use eframe::egui::Sense;
use eframe::egui::Ui;
use eframe::egui::Vec2;

/// Host-provided icon rendered in tabs, navigation rails, breadcrumbs, and drag previews.
#[derive(Clone)]
pub enum ShellIcon {
    /// Raster or SVG image asset (for example, `include_image!(...)`).
    Image(ImageSource<'static>),
    /// Procedural vector glyph painted directly into the target rectangle.
    Vector(fn(&Painter, Rect, Color32)),
    /// Short text or symbol glyph fallback.
    Glyph(&'static str),
}

impl ShellIcon {
    #[must_use]
    pub fn from_image(source: ImageSource<'static>) -> Self {
        Self::Image(source)
    }

    #[must_use]
    pub fn from_vector(paint: fn(&Painter, Rect, Color32)) -> Self {
        Self::Vector(paint)
    }

    #[must_use]
    pub fn from_glyph(glyph: &'static str) -> Self {
        Self::Glyph(glyph)
    }

    pub fn paint_at(&self, ui: &Ui, rect: Rect, tint: Color32) {
        match self {
            Self::Image(source) => {
                Image::new(source.clone()).paint_at(ui, rect);
            }
            Self::Vector(paint) => {
                paint(ui.painter(), rect, tint);
            }
            Self::Glyph(glyph) => {
                ui.painter().text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    *glyph,
                    FontId::proportional((rect.height() * 0.85).max(11.0)),
                    tint,
                );
            }
        }
    }

    pub fn add_inline(&self, ui: &mut Ui, size: Vec2, tint: Color32) -> Response {
        match self {
            Self::Image(source) => ui.add(Image::new(source.clone()).fit_to_exact_size(size)),
            Self::Vector(_) | Self::Glyph(_) => {
                let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
                self.paint_at(ui, rect, tint);
                response
            }
        }
    }
}
