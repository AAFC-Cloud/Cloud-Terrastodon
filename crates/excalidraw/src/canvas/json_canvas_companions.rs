use super::CanvasAssetDigest;
use super::CanvasAssets;
use super::CanvasImage;
use super::CanvasImageMime;
use super::CanvasRaster;
use super::CanvasScene;
use super::JsonCanvasNode;
use super::JsonCanvasNodeKind;
use super::canvas_discovery::online_only;
use crate::interactive_scene_fields::SceneFields;
use eyre::Context;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use std::collections::HashMap;
use std::fs;
use std::fs::File;
use std::fs::OpenOptions;
use std::io::Read;
use std::path::Path;
use std::path::PathBuf;
use teamy_cancellation::CancellationScope;

/// Authority for one explicit JSON Canvas companion import. Derive the
/// folder from the selected drawing and the leaf from a typed digest.
/// No user-supplied file or URL field ever becomes a path component.
pub(super) struct JsonCanvasCompanions<'a> {
    directory: PathBuf,
    prefix: String,
    folder: File,
    assets: CanvasAssets,
    loaded: HashMap<CanvasAssetDigest, CanvasImageMime>,
    scope: &'a CancellationScope,
}

pub(super) fn directory_name(path: &Path) -> Result<String> {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| eyre!("Expected a UTF-8 JSON Canvas filename"))?;
    Ok(format!("{name}.assets"))
}

impl<'a> JsonCanvasCompanions<'a> {
    pub fn read_drawing(path: &Path) -> Result<String> {
        let mut json = String::new();
        direct(path, false)?
            .read_to_string(&mut json)
            .wrap_err_with(|| format!("Reading {}", path.display()))?;
        Ok(json)
    }

    pub fn open(path: &Path, assets: CanvasAssets, scope: &'a CancellationScope) -> Result<Self> {
        let name = directory_name(path)?;
        let directory = path.with_file_name(&name);
        let folder = direct(&directory, true).wrap_err_with(|| format!(
            "Expected a local companion folder at {}. Use ordinary import to keep references instead", directory.display()
        ))?;
        Ok(Self {
            prefix: format!("{name}/"),
            directory,
            folder,
            assets,
            loaded: HashMap::new(),
            scope,
        })
    }

    pub fn image(
        &mut self,
        node: &JsonCanvasNode,
        scene: &mut CanvasScene,
    ) -> Result<Option<SceneFields>> {
        self.scope.bail_if_cancelled()?;
        if node.kind != JsonCanvasNodeKind::File || node.subpath.is_some() {
            return Ok(None);
        }
        let Some(name) = node
            .file
            .as_deref()
            .and_then(|path| path.strip_prefix(&self.prefix))
        else {
            return Ok(None);
        };
        let Some((stem, ext)) = name.split_once('.') else {
            return Ok(None);
        };
        let Ok(digest) = stem.parse::<CanvasAssetDigest>() else {
            return Ok(None);
        };
        let Some(mime) = companion_type(ext) else {
            return Ok(None);
        };
        let leaf = format!("{digest}.{}", mime.extension());
        if leaf != name {
            return Ok(None);
        }

        if let Some(previous) = self.loaded.get(&digest) {
            ensure!(
                *previous == mime,
                "Conflicting image types for companion {digest}"
            );
        } else {
            let candidate = self.directory.join(leaf);
            self.restore(&candidate, digest, mime)
                .wrap_err_with(|| format!("Restoring companion {}", candidate.display()))?;
            self.loaded.insert(digest, mime);
        }
        scene.image_record(digest, mime, node.bounds()).map(Some)
    }

    fn restore(&self, path: &Path, digest: CanvasAssetDigest, mime: CanvasImageMime) -> Result<()> {
        let mut file = direct(path, false)?;
        // Recheck the parent after opening the file, before reading data.
        confirm_location(&self.folder, &fs::symlink_metadata(&self.directory)?)?;
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)?;
        ensure!(
            CanvasAssetDigest::of(&bytes) == digest,
            "The companion contents do not match the exported filename"
        );
        self.scope.bail_if_cancelled()?;
        if mime == CanvasImageMime::Svg {
            // The canvas SVG reader disables both local and data URL resolution.
            CanvasImage::vector(&self.assets, std::str::from_utf8(&bytes)?)?;
        } else {
            let (raster, decoded) = CanvasRaster::decode(&bytes)?;
            ensure!(
                decoded == mime,
                "The companion does not match its image type"
            );
            CanvasImage::save(&self.assets, &raster, &bytes, mime)?;
        }
        Ok(())
    }

    pub fn finish(self) -> Result<()> {
        self.scope.bail_if_cancelled()?;
        ensure!(
            !self.loaded.is_empty(),
            "No CT-exported companion images matched this drawing. Use ordinary import to keep references."
        );
        Ok(())
    }
}

fn companion_type(extension: &str) -> Option<CanvasImageMime> {
    if extension == "svg" {
        Some(CanvasImageMime::Svg)
    } else {
        image::ImageFormat::from_extension(extension).and_then(CanvasImageMime::raster)
    }
}

/// Do not follow links, enter junctions, recall cloud placeholders or read
/// devices. Keep the directory open for the lifetime of the import.
fn direct(path: &Path, directory: bool) -> Result<File> {
    let metadata =
        fs::symlink_metadata(path).wrap_err_with(|| format!("Checking {}", path.display()))?;
    let correct_kind = if directory {
        metadata.is_dir()
    } else {
        metadata.is_file()
    };
    ensure!(
        correct_kind && !metadata.file_type().is_symlink() && !online_only(&metadata),
        "Expected a direct local {} at {}",
        if directory { "directory" } else { "file" },
        path.display()
    );
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // Keep Windows from redirecting an open or exchanging the directory.
        // https://learn.microsoft.com/windows/win32/api/fileapi/nf-fileapi-createfilew
        const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
        const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
        const FILE_SHARE_READ: u32 = 1;
        let flags = if directory {
            FILE_FLAG_BACKUP_SEMANTICS
        } else {
            0
        };
        options
            .custom_flags(flags | FILE_FLAG_OPEN_REPARSE_POINT)
            .share_mode(FILE_SHARE_READ);
    }
    let handle = options
        .open(path)
        .wrap_err_with(|| format!("Opening {}", path.display()))?;
    confirm_location(&handle, &metadata)?;
    Ok(handle)
}

fn confirm_location(file: &File, expected: &fs::Metadata) -> Result<()> {
    let actual = file.metadata()?;
    ensure!(
        actual.file_type() == expected.file_type()
            && !actual.file_type().is_symlink()
            && !online_only(&actual),
        "The companion location changed during import"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        ensure!(
            actual.dev() == expected.dev() && actual.ino() == expected.ino(),
            "The companion location changed during import"
        );
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
        ensure!(
            actual.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0,
            "Choose local companions without reparse points"
        );
    }
    Ok(())
}
