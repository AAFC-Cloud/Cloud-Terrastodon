use super::canvas_discovery::online_only;
use epaint_default_fonts::EMOJI_ICON;
use epaint_default_fonts::NOTO_EMOJI_REGULAR;
use epaint_default_fonts::UBUNTU_LIGHT;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use skrifa::FontRef;
use skrifa::MetadataProvider;
use skrifa::charmap::Charmap;
use skrifa::instance::LocationRef;
use skrifa::instance::Size;
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use std::sync::OnceLock;

/// The editor, world-space layout and PNG renderer share these typefaces.
/// System fonts are local display resources, never files in a drawing.
pub(super) struct CanvasFont {
    pub face: FontRef<'static>,
    pub characters: Charmap<'static>,
}

impl CanvasFont {
    fn read(bytes: &'static [u8]) -> Result<Self> {
        let face = FontRef::from_index(bytes, 0)?;
        Ok(Self {
            characters: face.charmap(),
            face,
        })
    }

    // Keep the same bundled order as egui's proportional family. Resolve
    // the optional collection only for text that can use it.
    pub fn scaled<T>(
        text: &str,
        configure: impl Fn(&'static Self) -> T,
    ) -> Result<([T; 3], Option<T>)> {
        static BUNDLED: OnceLock<Result<[CanvasFont; 3]>> = OnceLock::new();
        static CJK: OnceLock<Result<CanvasFont>> = OnceLock::new();
        let faces = BUNDLED
            .get_or_init(|| {
                Ok([
                    Self::read(UBUNTU_LIGHT)?,
                    Self::read(NOTO_EMOJI_REGULAR)?,
                    Self::read(EMOJI_ICON)?,
                ])
            })
            .as_ref()
            .map_err(|error| eyre!("Reading the bundled canvas typefaces failed. {error:#}"))?;
        let extra = canvas_cjk_font(text)
            .map(|data| CJK.get_or_init(|| Self::read(data)).as_ref())
            .transpose()
            .map_err(|error| eyre!("Reading the local canvas typeface failed. {error:#}"))?;
        Ok((faces.each_ref().map(&configure), extra.map(configure)))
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

    pub fn measure(source: &str, font_size: f64) -> Result<impl Fn(&str) -> f64 + use<>> {
        let (faces, extra) = Self::scaled(source, |font| {
            (
                &font.characters,
                font.face
                    .glyph_metrics(Size::new(font_size as f32), LocationRef::default()),
            )
        })?;
        let advance = move |ch| {
            faces
                .iter()
                .chain(&extra)
                .find_map(|(map, metrics)| metrics.advance_width(map.map(ch)?))
                .map(f64::from)
        };
        let missing = advance('?').unwrap_or(font_size * 0.6);
        Ok(move |word: &str| {
            Self::characters(word)
                .map(|ch| advance(ch).unwrap_or(missing))
                .sum()
        })
    }
}

/// An optional Han and kana fallback for drawing content. Only probe known
/// system font files, once per process, and share their bytes with egui.
pub fn canvas_cjk_font(text: &str) -> Option<&'static [u8]> {
    if text.is_ascii()
        || !text.chars().any(|ch| {
            matches!(ch,
                '\u{2e80}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' |
                '\u{ff01}'..='\u{ffef}' | '\u{20000}'..='\u{323af}'
            )
        })
    {
        return None;
    }
    static BYTES: OnceLock<Option<Vec<u8>>> = OnceLock::new();
    BYTES
        .get_or_init(|| {
            for path in system_fonts() {
                match read_face(&path) {
                    Ok(data) => return Some(data),
                    Err(error) => {
                        tracing::debug!(?path, %error, "Skipping unavailable canvas font")
                    }
                }
            }
            None
        })
        .as_deref()
}

fn read_face(path: &Path) -> Result<Vec<u8>> {
    let info = fs::symlink_metadata(path)?;
    ensure!(
        info.is_file() && !online_only(&info),
        "Not a local font file"
    );
    let bytes = fs::read(path)?;
    let face = FontRef::from_index(&bytes, 0)?;
    let available = face
        .charmap()
        .map('春')
        .is_some_and(|id| face.outline_glyphs().get(id).is_some());
    ensure!(available, "Missing Han outlines");
    Ok(bytes)
}

#[cfg(windows)]
fn system_fonts() -> impl Iterator<Item = PathBuf> {
    use std::path::Component;
    use std::path::Prefix;
    let dir = std::env::var_os("WINDIR")
        .map(PathBuf::from)
        .filter(|path| {
            path.is_absolute()
                && matches!(
                    path.components().next(),
                    Some(Component::Prefix(root)) if matches!(root.kind(), Prefix::Disk(_))
                )
        })
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"))
        .join("Fonts");
    ["msyh.ttc", "msjh.ttc", "msgothic.ttc", "YuGothM.ttc"]
        .into_iter()
        .map(move |name| dir.join(name))
}

#[cfg(not(windows))]
fn system_fonts() -> impl Iterator<Item = PathBuf> {
    [
        "/System/Library/Fonts/PingFang.ttc",
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/truetype/droid/DroidSansFallbackFull.ttf",
    ]
    .into_iter()
    .map(PathBuf::from)
}
