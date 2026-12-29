use super::CanvasTypeface;
use super::canvas_fallback_font::CanvasFallbackFont;
use epaint_default_fonts::EMOJI_ICON;
use epaint_default_fonts::HACK_REGULAR;
use epaint_default_fonts::NOTO_EMOJI_REGULAR;
use epaint_default_fonts::UBUNTU_LIGHT;
use eyre::Context;
use eyre::Result;
use eyre::eyre;
use skrifa::FontRef;
use skrifa::MetadataProvider;
use skrifa::charmap::Charmap;
use skrifa::instance::LocationRef;
use skrifa::instance::Size;
use std::sync::OnceLock;

/// The editor, world-space layout and PNG renderer share these typefaces.
/// System fonts are local display resources, never files in a drawing.
pub(super) struct CanvasFont {
    pub face: FontRef<'static>,
    pub characters: Charmap<'static>,
}

impl CanvasFont {
    fn read(name: &'static str, bytes: &'static [u8]) -> Result<Self> {
        // OnceLock caches parse errors too. Report a failure once even
        // when it is first encountered by the optional UI coverage check.
        let face = FontRef::from_index(bytes, 0)
            .inspect_err(|error| {
                tracing::warn!(name, %error, "Unable to parse a canvas typeface");
            })
            .wrap_err_with(|| format!("Reading canvas typeface {name}"))?;
        Ok(Self {
            characters: face.charmap(),
            face,
        })
    }

    pub fn bundled() -> Result<&'static [Self; 3]> {
        static BUNDLED: OnceLock<Result<[CanvasFont; 3]>> = OnceLock::new();
        BUNDLED
            .get_or_init(|| {
                Ok([
                    Self::read("Ubuntu Light", UBUNTU_LIGHT)?,
                    Self::read("Noto Emoji", NOTO_EMOJI_REGULAR)?,
                    Self::read("Emoji Icon", EMOJI_ICON)?,
                ])
            })
            .as_ref()
            .map_err(|error| eyre!("Reading the bundled canvas typefaces failed. {error:#}"))
    }

    /// Only PNG generation loads the optional outlines synchronously.
    pub fn for_raster(line: &str) -> Result<Option<&'static Self>> {
        static FALLBACK: OnceLock<Result<CanvasFont>> = OnceLock::new();
        if !CanvasFallbackFont::needed(line) {
            return Ok(None);
        }
        CanvasFallbackFont::load()
            .map(|font| {
                FALLBACK
                    .get_or_init(|| Self::read("system fallback", font.data()))
                    .as_ref()
            })
            .transpose()
            .map_err(|error| eyre!("Reading the local canvas typeface failed. {error:#}"))
    }

    /// Format controls can affect shaping, but have no outlines or advances
    /// of their own in the canvas's single-glyph renderer.
    pub fn characters(text: &str) -> impl Iterator<Item = char> {
        text.chars().filter_map(|ch| match ch {
            '\t' => Some(' '),
            '\u{200b}'..='\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2060}'
            | '\u{2066}'..='\u{2069}'
            | '\u{fe00}'..='\u{fe0f}'
            | '\u{feff}'
            | '\u{e0100}'..='\u{e01ef}' => None,
            _ if ch.is_control() => None,
            _ => Some(ch),
        })
    }

    // Scene geometry must not change as a local font loads, or between
    // machines. Reserve one em for each glyph outside the bundled faces.
    // PNG uses the same advance even when it draws a substitute.
    pub fn faces(family: CanvasTypeface) -> Result<[&'static CanvasFont; 4]> {
        static EXCALIFONT: OnceLock<Result<CanvasFont>> = OnceLock::new();
        static SKETCH: OnceLock<Result<CanvasFont>> = OnceLock::new();
        static MONO: OnceLock<Result<CanvasFont>> = OnceLock::new();
        let [sans, emoji, icon] = Self::bundled()?;
        let face = match family {
            CanvasTypeface::Sans => return Ok([sans, emoji, icon, sans]),
            CanvasTypeface::Excalifont => EXCALIFONT
                .get_or_init(|| Self::read("Excalifont", CanvasTypeface::EXCALIFONT_BYTES)),
            CanvasTypeface::Sketch => SKETCH
                .get_or_init(|| Self::read("Terrastodon Sketch", CanvasTypeface::SKETCH_BYTES)),
            CanvasTypeface::Mono => MONO.get_or_init(|| Self::read("Hack", HACK_REGULAR)),
        }
        .as_ref()
        .map_err(|e| eyre!("{e:#}"))?;
        Ok([face, sans, emoji, icon])
    }
    pub fn measure(font_size: f64) -> Result<impl Fn(&str) -> f64 + use<>> {
        Self::measure_family(font_size, CanvasTypeface::Sans)
    }
    pub fn measure_family(
        font_size: f64,
        family: CanvasTypeface,
    ) -> Result<impl Fn(&str) -> f64 + use<>> {
        let faces = Self::faces(family)?.map(|font| {
            (
                &font.characters,
                font.face
                    .glyph_metrics(Size::new(font_size as f32), LocationRef::default()),
            )
        });
        Ok(move |word: &str| {
            Self::characters(word)
                .map(|ch| {
                    faces
                        .iter()
                        .find_map(|(map, metrics)| metrics.advance_width(map.map(ch)?))
                        .map(f64::from)
                        .unwrap_or(font_size)
                })
                .sum()
        })
    }
}

#[test]
fn an_unreadable_face_identifies_the_failing_typeface() {
    let error = CanvasFont::read("Example face", b"invalid font")
        .err()
        .unwrap();
    assert!(error.to_string().contains("Example face"));
}

#[test]
fn mixed_text_keeps_unbundled_symbols_on_lines_without_han() -> Result<()> {
    use super::canvas_glyphs::CanvasGlyphs;
    use std::cell::OnceCell;

    let measure = CanvasFont::measure(30.)?;
    let symbol = "①";
    let joined = "春①";
    let before = [measure(symbol), measure(joined)];
    let missing = OnceCell::new();
    let (ink, width) = CanvasGlyphs::line(symbol, 30., &missing)?;
    let can_draw = if CanvasFallbackFont::needed(symbol) {
        CanvasFallbackFont::load()
            .map(|data| CanvasFont::read("system fallback", data.data()))
            .transpose()?
            .is_some_and(|font| {
                font.characters
                    .map('①')
                    .is_some_and(|id| font.face.outline_glyphs().get(id).is_some())
            })
    } else {
        true
    };
    assert_eq!(missing.get().copied(), (!can_draw).then_some('①'));
    assert!(!ink.is_empty());
    let (_, together) = CanvasGlyphs::line(joined, 30., &missing)?;
    let after = CanvasFont::measure(30.)?;
    assert_eq!([after(symbol), after(joined)], before);
    assert!((width - before[0]).abs() < 0.01);
    assert!((together - before[1]).abs() < 0.01);
    assert_eq!(after("\u{10fffd}"), 30.);
    Ok(())
}
