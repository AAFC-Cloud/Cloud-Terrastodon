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
                            tracing::debug!(?path, error = %format_args!("{error:#}"), "Skipping unavailable canvas font")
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
    let (path, info) = resolve_font_link(path)?;
    #[cfg(not(windows))]
    let info = fs::metadata(path)?;
    ensure!(
        info.is_file() && !online_only(&info),
        "Not a local font file: {path:?}"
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
fn resolve_font_link(path: &Path) -> Result<(PathBuf, fs::Metadata)> {
    use eyre::WrapErr;
    use std::collections::HashSet;
    use std::path::absolute;

    let mut entry = path.to_owned();
    let mut visited = HashSet::new();
    loop {
        // Windows can install a font as a link. Check each file target
        // before a metadata call can follow the next link to a server.
        let info = fs::symlink_metadata(&entry)
            .wrap_err_with(|| format!("Checking font path {entry:?}"))?;
        if !info.is_symlink() {
            return Ok((entry, info));
        }
        ensure!(
            !online_only(&info),
            "Font link {entry:?} is marked for recall"
        );
        ensure!(
            visited.insert(absolute(&entry)?),
            "Font link cycle at {entry:?}"
        );
        let link =
            fs::read_link(&entry).wrap_err_with(|| format!("Reading font link {entry:?}"))?;
        entry = font_link_target(&entry, &link)?;
    }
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
#[test]
#[ignore = "requires permission to create Windows file symlinks"]
fn chained_font_links_reach_the_local_file_and_reject_cycles() -> Result<()> {
    use std::os::windows::fs::symlink_file;
    let dir = tempfile::tempdir()?;
    let base = fs::canonicalize(dir.path())?;
    let fonts = base.join("Fonts");
    fs::create_dir(&fonts)?;
    let font = base.join("local.ttc");
    fs::write(&font, b"local font path test")?;
    symlink_file(r"..\local.ttc", fonts.join("middle.ttc"))?;
    let installed = fonts.join("installed.ttc");
    symlink_file("middle.ttc", &installed)?;
    // Try the ordinary path used by WINDIR as well as its verbatim form.
    for entry in [dir.path().join(r"Fonts\installed.ttc"), installed] {
        let (resolved, info) = resolve_font_link(&entry)?;
        assert!(info.is_file());
        assert!(!fs::symlink_metadata(&resolved)?.is_symlink());
        assert_eq!(fs::canonicalize(resolved)?, font);
    }

    let first = fonts.join("first.ttc");
    symlink_file("second.ttc", &first)?;
    symlink_file("first.ttc", fonts.join("second.ttc"))?;
    let error = resolve_font_link(&first).unwrap_err();
    assert!(error.to_string().contains("cycle"));
    Ok(())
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
