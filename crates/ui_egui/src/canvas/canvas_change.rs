use arboard::Clipboard;
use cloud_terrastodon_excalidraw::CanvasAssets;
use cloud_terrastodon_excalidraw::CanvasDocument;
use cloud_terrastodon_excalidraw::CanvasHistoryAction;
use cloud_terrastodon_excalidraw::CanvasIcon;
use cloud_terrastodon_excalidraw::CanvasImage;
use cloud_terrastodon_excalidraw::CanvasRaster;
use eyre::Context;
use eyre::Result;
use std::path::PathBuf;

pub(super) enum CanvasChange {
    Save(CanvasDocument, &'static str),
    History(CanvasHistoryAction),
    Paste([f64; 2]),
    Image(PathBuf, [f64; 2]),
    Icon(String, [f64; 2]),
}

impl CanvasChange {
    pub fn image(&self, assets: &CanvasAssets) -> Result<Option<(CanvasImage, [f64; 2])>> {
        match self {
            Self::Paste(at) => {
                let mut clipboard = Clipboard::new().wrap_err("Opening the clipboard")?;
                let data = clipboard
                    .get_image()
                    .wrap_err("Copy an image first or insert it from a file")?;
                let pixels = CanvasRaster::from_rgba(
                    data.width.try_into()?,
                    data.height.try_into()?,
                    data.bytes.into_owned(),
                )?;
                Ok(Some((CanvasImage::paste(assets, &pixels)?, *at)))
            }
            Self::Image(path, at) => Ok(Some((CanvasImage::read(assets, path)?, *at))),
            Self::Icon(key, at) => Ok(Some((CanvasIcon::prepare(assets, key)?, *at))),
            Self::Save(..) | Self::History(_) => Ok(None),
        }
    }
}
