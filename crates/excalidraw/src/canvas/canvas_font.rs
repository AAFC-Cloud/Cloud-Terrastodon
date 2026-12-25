use epaint_default_fonts::NOTO_EMOJI_REGULAR;
use epaint_default_fonts::UBUNTU_LIGHT;
use eyre::Result;
use eyre::eyre;
use skrifa::FontRef;
use skrifa::MetadataProvider;
use skrifa::charmap::Charmap;
use skrifa::instance::LocationRef;
use skrifa::instance::Size;
use std::sync::OnceLock;

/// The shared bundled typefaces used for world-space layout and PNG glyphs.
/// Only the scaled metrics depend on a label's current size.
pub(super) struct CanvasFont {
    pub face: FontRef<'static>,
    pub characters: Charmap<'static>,
}

impl CanvasFont {
    fn read(bytes: &'static [u8]) -> Result<Self> {
        let face = FontRef::new(bytes)?;
        Ok(Self {
            characters: face.charmap(),
            face,
        })
    }

    pub fn fonts() -> Result<&'static [Self; 2]> {
        static FONTS: OnceLock<Result<[CanvasFont; 2]>> = OnceLock::new();
        FONTS
            .get_or_init(|| Ok([Self::read(UBUNTU_LIGHT)?, Self::read(NOTO_EMOJI_REGULAR)?]))
            .as_ref()
            .map_err(|error| eyre!("Reading the bundled canvas typefaces failed. {error:#}"))
    }

    pub fn measure(font_size: f64) -> Result<impl Fn(&str) -> f64> {
        let faces = Self::fonts()?.each_ref().map(|font| {
            (
                &font.characters,
                font.face
                    .glyph_metrics(Size::new(font_size as f32), LocationRef::default()),
            )
        });
        Ok(move |word: &str| {
            word.chars()
                .map(|ch| {
                    faces
                        .iter()
                        .find_map(|(map, metrics)| metrics.advance_width(map.map(ch)?))
                        .map(f64::from)
                        .unwrap_or(font_size * 0.6)
                })
                .sum()
        })
    }
}
