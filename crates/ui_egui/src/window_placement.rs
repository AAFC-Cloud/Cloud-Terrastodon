//! Persisted physical-pixel root window placement.
//!
//! Replaces `eframe 0.36.2`'s `LogicalPosition` window persistence, which rescales
//! secondary-monitor positions by the primary monitor's DPI under `winit 0.30.13`
//! (moving a 100%-DPI secondary window offscreen when the primary display is 200% DPI)
//! and can overwrite saved bounds with Win32's `(-32000, -32000)` minimized coordinates.

use crate::screen_rect::ScreenRect;
use crate::window_placement_header::WindowPlacementHeader;
use crate::window_placement_v1::WindowPlacementV1;
use cloud_terrastodon_pathing::AppDir;
use eyre::Result;
use eyre::WrapErr;
use eyre::eyre;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use std::path::PathBuf;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering;

const PLACEMENT_FILE: &str = "egui_window_placement.json";
const CURRENT_SCHEMA_VERSION: u32 = 1;
static NEXT_TEMP_NONCE: AtomicU64 = AtomicU64::new(0);

/// Validated physical-pixel outer placement for the root desktop window.
///
/// Fields stay private so empty rectangles and Win32 iconic sentinel coordinates
/// `(-32000, -32000)` are unrepresentable.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct WindowPlacement {
    normal_rect: ScreenRect,
    maximized: bool,
}

impl WindowPlacement {
    /// Default persistence path inside Cloud Terrastodon's config directory,
    /// alongside `egui_window_state.ron` and `egui_ui_state.json`.
    #[must_use]
    pub(crate) fn default_path() -> PathBuf {
        AppDir::Config.join(PLACEMENT_FILE)
    }

    /// Construct a validated placement, rejecting Win32 minimized sentinel positions.
    #[must_use]
    pub(crate) const fn new(normal_rect: ScreenRect, maximized: bool) -> Option<Self> {
        if normal_rect.is_iconic_sentinel() {
            None
        } else {
            Some(Self {
                normal_rect,
                maximized,
            })
        }
    }

    #[must_use]
    pub(crate) const fn normal_rect(self) -> ScreenRect {
        self.normal_rect
    }

    #[must_use]
    pub(crate) const fn maximized(self) -> bool {
        self.maximized
    }

    /// Read persisted placement from `path`, returning `Ok(None)` when absent.
    ///
    /// # Errors
    ///
    /// Returns an error if the file exists but cannot be read or decoded.
    pub(crate) fn load(path: &Path) -> Result<Option<Self>> {
        match fs::read(path) {
            Ok(bytes) => Self::decode(&bytes)
                .map(Some)
                .wrap_err_with(|| format!("invalid window placement at {}", path.display())),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error).wrap_err_with(|| format!("reading {}", path.display())),
        }
    }

    /// Atomically save this placement to `path`.
    ///
    /// # Errors
    ///
    /// Returns an error when the directory or file cannot be written.
    pub(crate) fn save(self, path: &Path) -> Result<()> {
        let encoded = self.encode()?;
        let parent = path
            .parent()
            .ok_or_else(|| eyre!("window placement path has no parent: {}", path.display()))?;
        fs::create_dir_all(parent)
            .wrap_err_with(|| format!("creating config directory {}", parent.display()))?;
        let nonce = NEXT_TEMP_NONCE.fetch_add(1, Ordering::Relaxed);
        let temporary = parent.join(format!(
            ".egui_window_placement-{}-{nonce}.tmp",
            std::process::id()
        ));
        let result: Result<()> = (|| {
            fs::write(&temporary, encoded)?;
            fs::rename(&temporary, path)?;
            Ok(())
        })();
        if result.is_err() {
            let _cleanup = fs::remove_file(&temporary);
        }
        result.wrap_err_with(|| format!("saving window placement to {}", path.display()))
    }

    fn decode(bytes: &[u8]) -> Result<Self> {
        let header: WindowPlacementHeader = facet_json::from_slice(bytes)
            .wrap_err("window placement schema_version must be an unsigned JSON integer")?;
        let version = header
            .schema_version
            .ok_or_else(|| eyre!("window placement schema_version must be present"))?;
        match version {
            CURRENT_SCHEMA_VERSION => {
                let parsed: WindowPlacementV1 = facet_json::from_slice(bytes)?;
                let rect = ScreenRect::new(parsed.left, parsed.top, parsed.right, parsed.bottom)
                    .ok_or_else(|| eyre!("window placement rectangle must have positive size"))?;
                Self::new(rect, parsed.maximized).ok_or_else(|| {
                    eyre!("window placement cannot store minimized sentinel coordinates")
                })
            }
            _ => Err(eyre!(
                "unsupported window placement schema_version {version}"
            )),
        }
    }

    fn encode(self) -> Result<String> {
        Ok(facet_json::to_string_pretty(&WindowPlacementV1 {
            schema_version: CURRENT_SCHEMA_VERSION,
            left: self.normal_rect.left(),
            top: self.normal_rect.top(),
            right: self.normal_rect.right(),
            bottom: self.normal_rect.bottom(),
            maximized: self.maximized,
        })?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn round_trips_physical_window_placement() -> Result<()> {
        let dir = TempDir::new()?;
        let path = dir.path().join(PLACEMENT_FILE);
        assert_eq!(WindowPlacement::load(&path)?, None);

        let rect = ScreenRect::new(3993, 838, 4884, 1922).unwrap();
        let expected = WindowPlacement::new(rect, true).unwrap();
        expected.save(&path)?;
        assert_eq!(WindowPlacement::load(&path)?, Some(expected));

        // Atomic overwrite replaces the previous placement cleanly.
        let updated_rect = ScreenRect::new(400, 100, 2800, 1660).unwrap();
        let updated = WindowPlacement::new(updated_rect, false).unwrap();
        updated.save(&path)?;
        assert_eq!(WindowPlacement::load(&path)?, Some(updated));
        Ok(())
    }

    #[test]
    fn rejects_iconic_sentinel_inverted_and_unsupported_versions() {
        let iconic = ScreenRect::new(-32_000, -32_000, -31_686, -31_950).unwrap();
        assert_eq!(WindowPlacement::new(iconic, false), None);

        let sentinel_err = WindowPlacement::decode(
            br#"{"schema_version":1,"left":-32000,"top":-32000,"right":-31686,"bottom":-31950,"maximized":false}"#,
        )
        .unwrap_err();
        assert!(sentinel_err.to_string().contains("sentinel"));

        let inverted_err = WindowPlacement::decode(
            br#"{"schema_version":1,"left":500,"top":100,"right":400,"bottom":300,"maximized":false}"#,
        )
        .unwrap_err();
        assert!(inverted_err.to_string().contains("positive size"));

        let version_err =
            WindowPlacement::decode(br#"{"schema_version":99,"future_field":true}"#).unwrap_err();
        assert!(version_err.to_string().contains("schema_version 99"));

        let missing_version_err = WindowPlacement::decode(
            br#"{"left":100,"top":100,"right":500,"bottom":500,"maximized":false}"#,
        )
        .unwrap_err();
        assert!(missing_version_err.to_string().contains("schema_version"));
    }
}
