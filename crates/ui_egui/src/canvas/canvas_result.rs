use cloud_terrastodon_excalidraw::CanvasExport;
use cloud_terrastodon_excalidraw::CanvasId;
use cloud_terrastodon_excalidraw::CanvasSnapshot;
use std::path::PathBuf;

pub(super) enum CanvasResult {
    Opened(Box<CanvasSnapshot>),
    Recovered(CanvasId, Box<CanvasSnapshot>),
    Folders(Vec<PathBuf>),
    Exported(CanvasExport),
}
