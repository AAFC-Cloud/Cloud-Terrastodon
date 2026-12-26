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
    #[cfg(windows)]
    let path = &resolve_font_link(path)?;
    let info = fs::metadata(path)?;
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
fn on_drive(path: &Path) -> bool {
    use std::path::Component;
    use std::path::Prefix;
    path.is_absolute()
        && matches!(
            path.components().next(),
            Some(Component::Prefix(root)) if matches!(root.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_))
        )
}

#[cfg(windows)]
fn resolve_font_link(path: &Path) -> Result<PathBuf> {
    let info = fs::symlink_metadata(path)?;
    ensure!(!online_only(&info), "Font is marked for recall");
    if info.is_symlink() {
        // Windows can install a font as a link. A direct UNC target would
        // contact its server even for a metadata probe.
        return font_link_target(path, &fs::read_link(path)?);
    }
    Ok(path.to_owned())
}

#[cfg(windows)]
fn font_link_target(entry: &Path, link: &Path) -> Result<PathBuf> {
    let target = entry.with_file_name(link);
    ensure!(
        on_drive(&target),
        "Skipping a network or device font link to {link:?}"
    );
    Ok(target)
}

#[cfg(windows)]
#[test]
fn local_font_links_can_be_relative_or_verbatim_but_never_explicit_shares() {
    let entry = Path::new(r"C:\Windows\Fonts\example.ttc");
    let relative = Path::new(r"..\local.ttc");
    assert!(font_link_target(entry, relative).is_ok());
    let verbatim = Path::new(r"\\?\C:\Windows\Fonts\example.ttc");
    assert_eq!(
        font_link_target(verbatim, relative).unwrap(),
        Path::new(r"\\?\C:\Windows\local.ttc"),
    );
    for target in [r"D:\fonts\local.ttc", r"\\?\D:\fonts\local.ttc"] {
        assert_eq!(
            font_link_target(entry, Path::new(target)).unwrap(),
            Path::new(target)
        );
    }
    for target in [
        r"\\example.invalid\share\font.ttc",
        r"\\?\UNC\example.invalid\share\font.ttc",
    ] {
        let error = font_link_target(entry, Path::new(target)).unwrap_err();
        assert!(error.to_string().contains("example.invalid"));
    }
}

#[cfg(windows)]
fn system_fonts() -> impl Iterator<Item = PathBuf> {
    let dir = std::env::var_os("WINDIR")
        .map(PathBuf::from)
        .filter(|path| on_drive(path))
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
