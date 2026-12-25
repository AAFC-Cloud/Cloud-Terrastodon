use cloud_terrastodon_excalidraw::CanvasDocument;
use cloud_terrastodon_excalidraw::CanvasHistoryAction;
use cloud_terrastodon_excalidraw::CanvasIcon;
use cloud_terrastodon_excalidraw::CanvasImage;
use cloud_terrastodon_excalidraw::CanvasRect;
use cloud_terrastodon_excalidraw::CanvasSnapshot;
use cloud_terrastodon_excalidraw::CanvasStore;
use eyre::Context;
use eyre::Result;
use std::path::PathBuf;
use tokio::sync::oneshot;

pub(super) enum CanvasChange {
    Save(CanvasDocument, &'static str),
    History(CanvasHistoryAction),
    Paste(oneshot::Receiver<Result<(CanvasImage, CanvasRect)>>),
    Image(PathBuf, [f64; 2]),
    Icon(String, [f64; 2]),
}

impl CanvasChange {
    /// A pending image waits asynchronously for its turn. Never block one
    /// worker thread waiting for another to run on the same pool.
    pub async fn commit(self, store: CanvasStore, base: CanvasSnapshot) -> Result<CanvasSnapshot> {
        let apply: Box<dyn FnOnce() -> Result<CanvasSnapshot> + Send> = match self {
            Self::Save(doc, label) => Box::new(move || store.commit(&base, doc, label)),
            Self::History(action) => Box::new(move || store.change_history(&base, action)),
            Self::Paste(incoming) => {
                let (image, bounds) =
                    incoming.await.wrap_err("Screenshot processing stopped")??;
                let [x, y] = bounds.center();
                Box::new(move || image.insert(&store, &base, Some(x), Some(y), Some(bounds.width)))
            }
            Self::Image(path, [x, y]) => Box::new(move || {
                let image = CanvasImage::read(&store.assets(), &path)?;
                image.insert(&store, &base, Some(x), Some(y), None)
            }),
            Self::Icon(key, [x, y]) => Box::new(move || {
                let image = CanvasIcon::prepare(&store.assets(), &key)?;
                image.insert(&store, &base, Some(x), Some(y), None)
            }),
        };
        tokio::task::spawn_blocking(apply).await?
    }
}
