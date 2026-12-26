use super::canvas_font::CanvasFont;
use eyre::Result;
use eyre::eyre;
use skrifa::MetadataProvider;
use skrifa::instance::LocationRef;
use skrifa::instance::Size;
use skrifa::outline::DrawSettings;
use skrifa::outline::OutlinePen;
use std::cell::OnceCell;

/// Convert a line to outlines with the font stack used for canvas layout.
/// SVG output keeps accessible, escaped text.
#[derive(Default)]
pub(super) struct CanvasGlyphs {
    x: f32,
    path: String,
}

impl CanvasGlyphs {
    pub fn line(line: &str, size: f32, missing: &OnceCell<char>) -> Result<(String, f64)> {
        let mut pen = Self::default();
        let size = Size::new(size);
        let (faces, extra) = CanvasFont::scaled(line, |font| {
            (
                &font.characters,
                font.face.outline_glyphs(),
                font.face.glyph_metrics(size, LocationRef::default()),
            )
        })?;
        for ch in CanvasFont::characters(line) {
            let (id, (_, glyphs, metrics)) = faces
                .iter()
                .chain(&extra)
                .find_map(|face| face.0.map(ch).map(|id| (id, face)))
                .or_else(|| {
                    missing.get_or_init(|| ch);
                    faces[0].0.map('?').map(|id| (id, &faces[0]))
                })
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
