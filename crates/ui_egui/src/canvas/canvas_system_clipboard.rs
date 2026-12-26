use arboard::Clipboard;
use arboard::ImageData;
use arboard::Set;
use cloud_terrastodon_excalidraw::CanvasRaster;
use eyre::Context;
use eyre::Result;
use eyre::eyre;
#[cfg(windows)]
use std::num::NonZeroU32;
use std::sync::Mutex;

static CLIPBOARD: Mutex<()> = Mutex::new(());

/// Sample Windows' change counter during the gesture. Access to clipboard
/// contents stays on a worker. Some window stations report no counter.
#[derive(Clone, Copy)]
pub(super) struct CanvasSystemClipboard {
    #[cfg(windows)]
    sequence: Option<NonZeroU32>,
}

impl CanvasSystemClipboard {
    pub fn current() -> Self {
        Self {
            #[cfg(windows)]
            sequence: clipboard_win::seq_num(),
        }
    }

    pub fn unmatched_release() -> Option<Self> {
        let current = Self::current();
        // This only queries the available formats. Do not reopen a large
        // Excalidraw selection or enqueue a second operation on key-up.
        #[cfg(windows)]
        if clipboard_win::is_format_avail(clipboard_win::formats::CF_UNICODETEXT) {
            return None;
        }
        Some(current)
    }

    #[cfg(windows)]
    fn unchanged(self, now: Option<NonZeroU32>) -> bool {
        self.sequence.is_none() || self.sequence == now
    }

    pub fn write(self, text: String) -> Result<()> {
        self.publish(|writer| writer.text(text).wrap_err("Copying the selection"))
    }

    pub fn write_image(self, pixels: CanvasRaster) -> Result<()> {
        let [width, height] = pixels.size();
        let image = ImageData {
            width: width.try_into()?,
            height: height.try_into()?,
            bytes: pixels.into_bytes().into(),
        };
        self.publish(|writer| {
            writer
                .image(image)
                .wrap_err("Copying the drawing as an image")
        })
    }

    fn publish(self, write: impl FnOnce(Set<'_>) -> Result<()>) -> Result<()> {
        let _lock = CLIPBOARD
            .lock()
            .map_err(|_| eyre!("Clipboard write interrupted"))?;
        let mut clipboard = Clipboard::new().wrap_err("Opening the clipboard")?;
        // With arboard 3.6 the Windows Set builder opens the clipboard.
        // Check the sequence after its open retries and before writing.
        let writer = clipboard.set();
        #[cfg(windows)]
        eyre::ensure!(
            self.unchanged(clipboard_win::seq_num()),
            "Clipboard changed while preparing the copy. Copy again."
        );
        write(writer)
    }

    /// egui-winit sends text on paste key-down, then an unmatched V release
    /// for both text and image transfers. Inspect the current format on that
    /// release. A previous text event does not imply the next paste is text.
    /// The explicit Paste image action also works for a mixed clipboard.
    pub fn image(self, _fallback: bool) -> Result<Option<CanvasRaster>> {
        let _lock = CLIPBOARD
            .lock()
            .map_err(|_| eyre!("Clipboard read interrupted"))?;
        #[cfg(windows)]
        let check = || -> Result<()> {
            eyre::ensure!(
                self.unchanged(clipboard_win::seq_num()),
                "Clipboard changed before capture. Copy the intended image and paste again."
            );
            Ok(())
        };
        #[cfg(windows)]
        check()?;
        let mut clipboard = Clipboard::new().wrap_err("Opening the clipboard")?;
        #[cfg(not(windows))]
        if _fallback {
            match clipboard.get_text() {
                Ok(text) if !text.is_empty() => return Ok(None),
                Ok(_) | Err(arboard::Error::ContentNotAvailable) => {}
                Err(error) => return Err(error).wrap_err("Inspecting the clipboard"),
            }
        }
        let data = clipboard
            .get_image()
            .wrap_err("Copy an image first or insert it from a file")?;
        #[cfg(windows)]
        check()?;
        CanvasRaster::from_rgba(
            data.width.try_into()?,
            data.height.try_into()?,
            data.bytes.into_owned(),
        )
        .map(Some)
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn an_unavailable_counter_is_not_itself_a_clipboard_change() {
        let first = NonZeroU32::new(41);
        let next = NonZeroU32::new(42);
        let unknown = CanvasSystemClipboard { sequence: None };
        assert!(unknown.unchanged(None));
        assert!(unknown.unchanged(first));
        let known = CanvasSystemClipboard { sequence: first };
        assert!(known.unchanged(first));
        assert!(!known.unchanged(None));
        assert!(!known.unchanged(next));
    }
}
