use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_excalidraw::CanvasDocument;
use cloud_terrastodon_excalidraw::CanvasHistoryAction;
use cloud_terrastodon_excalidraw::CanvasIcon;
use cloud_terrastodon_excalidraw::CanvasIconKey;
use cloud_terrastodon_excalidraw::CanvasImage;
use cloud_terrastodon_excalidraw::CanvasRaster;
use cloud_terrastodon_excalidraw::CanvasRect;
use cloud_terrastodon_excalidraw::CanvasSnapshot;
use cloud_terrastodon_excalidraw::CanvasStore;
use cloud_terrastodon_excalidraw::CanvasTitle;
use eyre::Context;
use eyre::Result;
use tokio::sync::oneshot;

type PreparedPaste = oneshot::Receiver<Result<Option<(CanvasImage, CanvasRect)>>>;

pub(super) enum CanvasChange {
    Save(CanvasDocument, &'static str),
    View(CanvasDocument),
    History(CanvasHistoryAction),
    Rename(CanvasTitle),
    CopySelection {
        cut: bool,
        deliver: Box<dyn FnOnce(String) -> Result<()> + Send>,
    },
    CopyImage(Box<dyn FnOnce(CanvasRaster) -> Result<()> + Send>),
    PasteSelection(String, [f64; 2]),
    Paste(PreparedPaste),
    Icon(CanvasIconKey, [f64; 2]),
}

impl CanvasChange {
    /// The editor already holds the next state for local edits. Other
    /// commands resolve on the worker against the last committed revision.
    pub fn queued_command(&self) -> bool {
        !matches!(self, Self::Save(..) | Self::View(_))
    }

    pub fn replaces_document(&self) -> bool {
        self.queued_command()
            && !matches!(
                self,
                Self::CopySelection { cut: false, .. } | Self::CopyImage(_) | Self::Rename(_)
            )
    }

    /// A pending image waits asynchronously for its turn. Never block one
    /// worker thread waiting for another to run on the same pool.
    pub async fn commit(
        self,
        store: CanvasStore,
        base: CanvasSnapshot,
        scope: &CancellationScope,
    ) -> Result<CanvasSnapshot> {
        let apply: Box<dyn FnOnce() -> Result<CanvasSnapshot> + Send> = match self {
            Self::View(doc) => Box::new(move || store.save_editor_view(&base, doc)),
            Self::Save(doc, label) => Box::new(move || store.commit(&base, doc, label)),
            Self::Rename(title) => Box::new(move || {
                let summary = store.rename(&base.summary, title)?;
                Ok(CanvasSnapshot {
                    summary,
                    document: base.document,
                })
            }),
            Self::CopySelection { cut, deliver } => Box::new(move || {
                store.copy_elements(&base, cut, |clip, assets| deliver(clip.to_text(assets)?))
            }),
            Self::CopyImage(deliver) => {
                let preparation = scope.clone();
                let doc = base.document.clone();
                let pixels = tokio::task::spawn_blocking(move || {
                    store.assets().clipboard_image(&doc, &preparation)
                })
                .await??;
                scope.bail_if_cancelled()?;
                Box::new(move || {
                    deliver(pixels)?;
                    Ok(base)
                })
            }
            Self::PasteSelection(text, at) => Box::new(move || store.paste_text(&base, text, at)),
            Self::History(action) => {
                // Rapid shortcuts and a failed preceding operation can exhaust
                // history before the next frame. This is a UI no-op, whereas
                // a direct CLI request still reports an unavailable step.
                if action.target(&base.summary.revision).is_err() {
                    return Ok(base);
                }
                Box::new(move || store.change_history(&base, action))
            }
            Self::Paste(incoming) => {
                let Some((image, bounds)) =
                    incoming.await.wrap_err("Image processing stopped")??
                else {
                    // egui had already handled a text paste on key-down.
                    return Ok(base);
                };
                Box::new(move || image.insert_at(&store, &base, bounds))
            }
            Self::Icon(key, center) => {
                Box::new(move || CanvasIcon::insert(&store, &base, key, center, None))
            }
        };
        // Protect this one dispatched mutation. Waiting for a prepared
        // image or starting the next queued action remains cancellable.
        scope
            .deferred("Publishing one canvas action", async move |_| {
                tokio::task::spawn_blocking(apply).await?
            })
            .await
    }
}
