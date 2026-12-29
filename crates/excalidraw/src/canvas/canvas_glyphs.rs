use super::CanvasTypeface;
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
    #[cfg(test)]
    pub fn line(line: &str, size: f32, missing: &OnceCell<char>) -> Result<(String, f64)> {
        Self::line_in(line, size, CanvasTypeface::Sans, missing)
    }
    pub fn line_in(
        line: &str,
        size: f32,
        family: CanvasTypeface,
        missing: &OnceCell<char>,
    ) -> Result<(String, f64)> {
        let mut pen = Self::default();
        let em = size;
        let size = Size::new(em);
        let at_size = |font: &'static CanvasFont| {
            (
                &font.characters,
                font.face.outline_glyphs(),
                font.face.glyph_metrics(size, LocationRef::default()),
            )
        };
        let faces = CanvasFont::faces(family)?.map(at_size);
        let extra = CanvasFont::for_raster(line)?.map(at_size);
        for ch in CanvasFont::characters(line) {
            let bundled = faces
                .iter()
                .find_map(|face| face.0.map(ch).map(|id| (id, face)));
            let (id, (_, glyphs, metrics)) = bundled
                .or_else(|| {
                    let face = extra.as_ref()?;
                    let id = face.0.map(ch)?;
                    (ch.is_whitespace() || face.1.get(id).is_some()).then_some((id, face))
                })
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
            // Keep the same one-em cell that layout reserved for this
            // character, even if a local face uses a different advance.
            pen.x += bundled
                .and_then(|_| metrics.advance_width(id))
                .unwrap_or(em);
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
