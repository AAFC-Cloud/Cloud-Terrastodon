use super::canvas_discovery::online_only;
use super::canvas_font::CanvasFont;
use eyre::Result;
use eyre::ensure;
use skrifa::FontRef;
use skrifa::MetadataProvider;
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use std::sync::OnceLock;

/// An optional local outline font for characters outside the bundled stack.
/// Display and raster export share one copy. It is never an asset in a scene.
pub struct CanvasFallbackFont(Vec<u8>);

static INSTALLED: OnceLock<Option<CanvasFallbackFont>> = OnceLock::new();

impl CanvasFallbackFont {
    /// A line of symbols may use the same glyphs as a neighboring Han
    /// label. Test character coverage independently for each line.
    pub fn needed(text: &str) -> bool {
        if text.is_ascii() {
            return false;
        }
        let Ok(faces) = CanvasFont::bundled() else {
            return false;
        };
        CanvasFont::characters(text)
            .any(|ch| !ch.is_ascii() && !faces.iter().any(|face| face.characters.map(ch).is_some()))
    }

    /// Safe during an egui pass. A probe running on a worker never blocks this check.
    pub fn checked() -> bool {
        INSTALLED.get().is_some()
    }

    /// Return the result so far without probing files or waiting for a worker.
    pub fn cached() -> Option<&'static Self> {
        INSTALLED.get().and_then(Option::as_ref)
    }

    /// Probe known local paths once. Call only on a blocking worker or during export.
    pub fn load() -> Option<&'static Self> {
        INSTALLED
            .get_or_init(|| {
                for path in system_fonts() {
                    match read_face(&path) {
                        Ok(data) => return Some(Self(data)),
                        Err(error) => {
                            tracing::debug!(?path, %error, "Skipping unavailable canvas font")
                        }
                    }
                }
                None
            })
            .as_ref()
    }

    pub fn data(&'static self) -> &'static [u8] {
        &self.0
    }
}

fn read_face(path: &Path) -> Result<Vec<u8>> {
    // Known font directories on Unix often contain package-manager
    // symlinks. Do not follow Windows reparse points to network locations.
    #[cfg(unix)]
    let info = fs::metadata(path)?;
    #[cfg(not(unix))]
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
        "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/google-noto-cjk/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/truetype/droid/DroidSansFallbackFull.ttf",
    ]
    .into_iter()
    .map(PathBuf::from)
}
