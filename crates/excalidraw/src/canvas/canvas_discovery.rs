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
use teamy_cancellation::CancellationScope;

/// Discovery only visits explicit roots. Ordinary images and unrelated JSON
/// documents are ignored. Invalid drawing files and I/O failures are visible.
#[derive(Debug, Default, Clone, Facet)]
pub struct CanvasDiscovery {
    pub files: Vec<CanvasFile>,
    pub errors: Vec<String>,
}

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
        if add {
            ensure!(
                absolute.is_dir(),
                "The discovery root must be an existing folder"
            );
            ensure!(
                !is_link(&fs::symlink_metadata(&absolute)?),
                "Select the target directory directly, outside a junction or symlink"
            );
        }
        fs::create_dir_all(&self.directory)?;
        let _lock = lock(&self.directory.join("folders.lock"))?;
        let mut folders = self.folders()?;
        if add {
            let root = fs::canonicalize(&absolute)?;
            if !folders
                .iter()
                .any(|p| fs::canonicalize(p).is_ok_and(|r| r == root))
            {
                folders.push(absolute);
            }
        } else {
            folders.retain(|p| p != &absolute);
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
            let canonical = match fs::canonicalize(&root) {
                Ok(path) => path,
                Err(e) => {
                    result.errors.push(format!("{} · {e}", root.display()));
                    continue;
                }
            };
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
                    if is_link(&info) {
                        continue;
                    }
                    if info.is_dir() {
                        pending.push(path);
                    } else if info.is_file()
                        && let Some(format) = CanvasFormat::for_path(&path)
                    {
                        match CanvasSource::inspect(&path, format) {
                            Ok(Some(row)) => result.files.push(row),
                            Ok(None) => {}
                            Err(_)
                                if path
                                    .extension()
                                    .is_some_and(|v| v.eq_ignore_ascii_case("json")) => {}
                            Err(e) => result.errors.push(format!("{} · {e:#}", path.display())),
                        }
                    }
                }
            }
        }
        result.files.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(result)
    }
}

fn children(dir: &Path, root: &Path, seen: &mut HashSet<PathBuf>) -> Result<Option<fs::ReadDir>> {
    let metadata = fs::symlink_metadata(dir)?;
    if is_link(&metadata) || !metadata.is_dir() {
        return Ok(None);
    }
    let canonical = fs::canonicalize(dir)?;
    if !canonical.starts_with(root) || !seen.insert(canonical) {
        return Ok(None);
    }
    Ok(Some(
        fs::read_dir(dir).wrap_err("Listing configured canvas folder")?,
    ))
}

fn is_link(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // Junctions and cloud placeholders can also be reparse points.
        if metadata.file_attributes() & 0x400 != 0 {
            return true;
        }
    }
    metadata.file_type().is_symlink()
}

cloud_terrastodon_registry::register_thing!(CanvasDiscovery);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CanvasScene;
    use teamy_cancellation::CancellationToken;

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
