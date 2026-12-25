use super::CanvasFile;
use super::CanvasFormat;
use super::CanvasStore;
use super::canvas_source::CanvasSource;
use super::canvas_store::lock;
use super::canvas_store::read;
use super::canvas_store::save;
use eyre::Context;
use eyre::Result;
use eyre::ensure;
use facet::Facet;
use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use teamy_cancellation::CancellationError;
use teamy_cancellation::CancellationScope;

/// Discovery only visits explicit roots. Ordinary images and unrelated JSON
/// documents are ignored. Invalid drawing files and I/O failures are visible.
#[derive(Debug, Default, Clone, Facet)]
pub struct CanvasDiscovery {
    pub files: Vec<CanvasFile>,
    pub skipped_online_only: usize,
    pub errors: Vec<String>,
}

cloud_terrastodon_registry::register_thing!(CanvasDiscovery);

impl CanvasStore {
    pub fn folders(&self) -> Result<Vec<PathBuf>> {
        let path = self.directory.join("folders.json");
        if !path.try_exists()? {
            return Ok(Vec::new());
        }
        read(&path)
    }

    /// Only edit the list of search roots, never the contents of a folder.
    /// An unavailable root can still be removed using its recorded path.
    pub fn configure_folder(&self, path: &Path, add: bool) -> Result<Vec<PathBuf>> {
        ensure!(!path.as_os_str().is_empty(), "Select a folder");
        let absolute = std::path::absolute(path)?;
        // Resolve an explicitly chosen alias once. Store the actual target
        // so a retargeted junction cannot silently expand the search later.
        let resolved = if add {
            let info = fs::symlink_metadata(&absolute)
                .wrap_err_with(|| format!("Opening {}", absolute.display()))?;
            ensure!(!online_only(&info), "Choose a folder available locally");
            let target = dunce::canonicalize(&absolute)?;
            let local = fs::metadata(&target)?;
            ensure!(
                local.is_dir() && !online_only(&local),
                "Choose an existing local folder"
            );
            Some(target)
        } else {
            None
        };
        fs::create_dir_all(&self.directory)?;
        let _lock = lock(&self.directory.join("folders.lock"))?;
        let mut folders = self.folders()?;
        if let Some(root) = resolved {
            if !folders.iter().any(|p| same_root(p, &absolute, Some(&root))) {
                folders.push(root);
            }
        } else {
            let target = dunce::canonicalize(&absolute).ok();
            folders.retain(|p| !same_root(p, &absolute, target.as_deref()));
        }
        save(&self.directory.join("folders.json"), &folders)?;
        Ok(folders)
    }

    pub fn discover(&self, scope: &CancellationScope) -> Result<CanvasDiscovery> {
        let roots = self.folders()?;
        let mut result = CanvasDiscovery::default();
        let mut seen = HashSet::new();
        for root in roots {
            scope.bail_if_cancelled()?;
            // A registered folder can later become an online-only entry.
            // Check its metadata before asking Windows to open it by handle.
            match fs::symlink_metadata(&root) {
                Ok(info) if online_only(&info) => {
                    result.skipped_online_only += 1;
                    continue;
                }
                Ok(info) if info.file_type().is_symlink() => {
                    result.errors.push(format!(
                        "{} is now a link. Choose the target explicitly.",
                        root.display()
                    ));
                    continue;
                }
                Ok(_) => {}
                Err(e) => {
                    result.errors.push(format!("{} · {e}", root.display()));
                    continue;
                }
            }
            let canonical = match fs::canonicalize(&root) {
                Ok(path) => path,
                Err(e) => {
                    result.errors.push(format!("{} · {e}", root.display()));
                    continue;
                }
            };
            // Pin the full path, including any ancestor junctions. If the
            // selected location has since been redirected, ask for a new
            // selection before walking a different tree.
            if dunce::simplified(&canonical) != dunce::simplified(&root) {
                result.errors.push(format!(
                    "{} now resolves elsewhere. Choose the target explicitly.",
                    root.display()
                ));
                continue;
            }
            let mut pending = vec![root];
            while let Some(dir) = pending.pop() {
                scope.bail_if_cancelled()?;
                let entries = match children(&dir, &canonical, &mut seen) {
                    Ok(Some(entries)) => entries,
                    Ok(None) => continue,
                    Err(e) => {
                        result.errors.push(format!("{} · {e:#}", dir.display()));
                        continue;
                    }
                };
                for entry in entries {
                    scope.bail_if_cancelled()?;
                    let entry = match entry {
                        Ok(entry) => entry,
                        Err(e) => {
                            result.errors.push(format!("{} · {e}", dir.display()));
                            continue;
                        }
                    };
                    let path = entry.path();
                    let info = match fs::symlink_metadata(&path) {
                        Ok(info) => info,
                        Err(e) => {
                            result.errors.push(format!("{} · {e}", path.display()));
                            continue;
                        }
                    };
                    if info.file_type().is_symlink() {
                        continue;
                    }
                    if online_only(&info) {
                        if info.is_dir() || CanvasFormat::for_path(&path).is_some() {
                            result.skipped_online_only += 1;
                        }
                        continue;
                    }
                    if info.is_dir() {
                        pending.push(path);
                    } else if info.is_file()
                        && let Some(format) = CanvasFormat::for_path(&path)
                    {
                        match CanvasSource::inspect(&path, format, scope) {
                            Ok(Some(row)) => result.files.push(row),
                            Ok(None) => {}
                            Err(e) if e.downcast_ref::<CancellationError>().is_some() => {
                                return Err(e);
                            }
                            Err(e) => result.errors.push(format!("{} · {e:#}", path.display())),
                        }
                    }
                }
            }
        }
        scope.bail_if_cancelled()?;
        result.files.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(result)
    }
}

fn children(dir: &Path, root: &Path, seen: &mut HashSet<PathBuf>) -> Result<Option<fs::ReadDir>> {
    let metadata = fs::symlink_metadata(dir)?;
    ensure!(
        !metadata.file_type().is_symlink() && metadata.is_dir(),
        "This folder is no longer a local directory. Choose its target explicitly."
    );
    ensure!(
        !online_only(&metadata),
        "Make the folder available locally before scanning"
    );
    let canonical = fs::canonicalize(dir)?;
    if !canonical.starts_with(root) || !seen.insert(canonical) {
        return Ok(None);
    }
    Ok(Some(
        fs::read_dir(dir).wrap_err("Listing configured canvas folder")?,
    ))
}

fn same_root(stored: &Path, requested: &Path, target: Option<&Path>) -> bool {
    let stored = dunce::simplified(stored);
    let requested = dunce::simplified(requested);
    if stored == requested {
        return true;
    }
    if let Some(target) = target {
        return stored == target;
    }
    // A drive can be unplugged between adding and removing a folder.
    cfg!(windows)
        && stored
            .as_os_str()
            .eq_ignore_ascii_case(requested.as_os_str())
}

pub(super) fn online_only(_metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        needs_recall(_metadata.file_attributes())
    }
    #[cfg(not(windows))]
    false
}

// Windows marks both hydrated and unhydrated sync items as reparse points.
// FileType::is_symlink already detects name surrogates including junctions.
// https://learn.microsoft.com/windows/win32/fileio/file-attribute-constants
#[cfg(windows)]
fn needs_recall(attributes: u32) -> bool {
    const OFFLINE: u32 = 0x1000;
    const RECALL_ON_OPEN: u32 = 0x40000;
    const RECALL_ON_DATA_ACCESS: u32 = 0x400000;
    attributes & (OFFLINE | RECALL_ON_OPEN | RECALL_ON_DATA_ACCESS) != 0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CanvasScene;
    use teamy_cancellation::CancellationToken;

    #[test]
    fn unrelated_json_is_ignored_but_unreadable_objects_and_missing_elements_are_reported()
    -> Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path().join("drawings");
        let store = CanvasStore::new(dir.path().join("profile"));
        fs::create_dir(&root)?;
        fs::write(
            root.join("settings.json"),
            r#"{"type":"preferences","elements":[]}"#,
        )?;
        fs::write(root.join("array.json"), "[1, 2]")?;
        fs::write(root.join("missing.json"), r#"{"type":"excalidraw"}"#)?;
        fs::write(
            root.join("broken.JSON"),
            r#"{"type":"excalidraw","elements":["#,
        )?;
        fs::write(root.join("read-error.json"), [255, 255])?;
        let scene = CanvasScene::blank()?.excalidraw_json(&store.assets())?;
        fs::write(root.join("readable.json"), format!("\u{feff}  {scene}"))?;
        store.configure_folder(&root, true)?;
        CancellationToken::new().with_scope(|scope| {
            let result = store.discover(&scope)?;
            assert_eq!(result.files.len(), 1);
            assert_eq!(
                result.files[0].path,
                dunce::canonicalize(&root)?.join("readable.json")
            );
            assert_eq!(result.errors.len(), 3, "{:?}", result.errors);
            for name in ["missing.json", "broken.JSON", "read-error.json"] {
                assert!(result.errors.iter().any(|e| e.contains(name)));
            }
            assert!(store.import(&root.join("settings.json")).is_err());
            Ok(())
        })
    }

    #[cfg(windows)]
    #[test]
    fn local_reparse_points_and_case_variants_are_distinct_from_online_only_files() -> Result<()> {
        assert!(!needs_recall(0x400));
        for offline in [0x1000, 0x40000, 0x400000] {
            assert!(needs_recall(0x400 | offline));
        }
        let dir = tempfile::tempdir()?;
        let store = CanvasStore::new(dir.path().join("profile"));
        let mixed_case = dir.path().join("MyDrawings");
        let alternate = dir.path().join("mydrawings");
        fs::create_dir(&mixed_case)?;
        store.configure_folder(&mixed_case, true)?;
        assert!(store.configure_folder(&alternate, false)?.is_empty());
        Ok(())
    }

    #[test]
    fn discovery_is_opt_in_read_only_and_mime_aware() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = CanvasStore::new(dir.path().join("library"));
        let root = dir.path().join("selected");
        let nested = root.join("nested");
        fs::create_dir_all(&nested)?;
        let drawing = CanvasScene::blank()?.excalidraw_json(&store.assets())?;
        fs::write(dir.path().join("outside.excalidraw"), &drawing)?;
        fs::write(root.join("scene.json"), &drawing)?;
        fs::write(root.join("other.json"), facet_json::to_string(&[1, 2])?)?;
        fs::write(
            root.join("ordinary.png"),
            include_bytes!("../../tests/fixtures/excalidraw/smiley.png"),
        )?;
        fs::write(root.join("ordinary.svg"), "<svg/>")?;
        let source = nested.join("scene.PNG");
        let png = include_bytes!("../../tests/fixtures/excalidraw/smiley_embedded_v2.png");
        fs::write(&source, png)?;
        fs::write(
            nested.join("scene.svg"),
            include_bytes!("../../tests/fixtures/excalidraw/test_embedded_v1.svg"),
        )?;
        fs::write(
            nested.join("sample.canvas"),
            include_bytes!("../../tests/fixtures/jsoncanvas/sample.canvas"),
        )?;
        CancellationToken::new().with_scope(|scope| {
            assert!(store.discover(&scope)?.files.is_empty());
            store.configure_folder(&root, true)?;
            store.configure_folder(&nested, true)?;
            let result = store.discover(&scope)?;
            assert!(result.errors.is_empty(), "{:?}", result.errors);
            assert_eq!(result.files.len(), 4);
            assert!(!store.assets().directory.exists());
            assert!(store.import(&root.join("ordinary.png")).is_err());
            let imported = store.import(&source)?;
            store.apply(
                &imported,
                &[crate::CanvasAction::SelectAll, crate::CanvasAction::Delete],
            )?;
            assert_eq!(fs::read(&source)?, png);
            store.configure_folder(&root, false)?;
            assert_eq!(store.discover(&scope)?.files.len(), 3);
            Ok(())
        })
    }
}
