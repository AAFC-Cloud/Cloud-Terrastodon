use epaint_default_fonts::NOTO_EMOJI_REGULAR;
use epaint_default_fonts::UBUNTU_LIGHT;
use eyre::Result;
use eyre::eyre;
use skrifa::FontRef;
use skrifa::MetadataProvider;
use skrifa::instance::LocationRef;
use skrifa::instance::Size;
use skrifa::outline::DrawSettings;
use skrifa::outline::OutlinePen;

/// Convert a line to outlines for PNG rendering without system font queries.
/// SVG output keeps accessible, escaped text.
#[derive(Default)]
pub(super) struct CanvasGlyphs {
    x: f32,
    path: String,
}

impl CanvasGlyphs {
    pub fn line(line: &str, size: f32) -> Result<(String, f64)> {
        let mut pen = Self::default();
        let size = Size::new(size);
        let fonts = [
            FontRef::new(UBUNTU_LIGHT)?,
            FontRef::new(NOTO_EMOJI_REGULAR)?,
        ];
        let faces = fonts
            .iter()
            .map(|font| {
                (
                    font.charmap(),
                    font.outline_glyphs(),
                    font.glyph_metrics(size, LocationRef::default()),
                )
            })
            .collect::<Vec<_>>();
        for ch in line.chars() {
            let (id, (_, glyphs, metrics)) = faces
                .iter()
                .find_map(|face| face.0.map(ch).map(|id| (id, face)))
                .or_else(|| faces[0].0.map('?').map(|id| (id, &faces[0])))
                .ok_or_else(|| eyre!("No font for {ch}"))?;
            if let Some(glyph) = glyphs.get(id) {
                glyph.draw(
                    DrawSettings::unhinted(size, LocationRef::default()),
                    &mut pen,
                )?;
            }
            if let Some(width) = metrics.advance_width(id) {
                pen.x += width;
            }
        }
        Ok((pen.path, f64::from(pen.x)))
    }
}

impl OutlinePen for CanvasGlyphs {
    fn move_to(&mut self, x: f32, y: f32) {
        self.path.push_str(&format!("M{:.3} {:.3}", self.x + x, -y));
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.path.push_str(&format!("L{:.3} {:.3}", self.x + x, -y));
    }
    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        self.path.push_str(&format!(
            "Q{:.3} {:.3} {:.3} {:.3}",
            self.x + cx,
            -cy,
            self.x + x,
            -y
        ));
    }
    fn curve_to(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) {
        self.path.push_str(&format!(
            "C{:.3} {:.3} {:.3} {:.3} {:.3} {:.3}",
            self.x + a,
            -b,
            self.x + c,
            -d,
            self.x + x,
            -y
        ));
    }
    fn close(&mut self) {
        self.path.push('Z');
    }
}
