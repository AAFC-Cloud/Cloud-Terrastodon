use super::canvas_crop_drag::CanvasCropDrag;
use super::canvas_crop_handle::CanvasCropHandle;
use super::canvas_editor::CanvasEditor;
use super::canvas_gesture::CanvasGesture;
use super::canvas_painter::CanvasPainter;
use super::canvas_textures::CanvasTextures;
use super::canvas_tool::CanvasTool;
use cloud_terrastodon_excalidraw::CanvasAction;
use cloud_terrastodon_excalidraw::CanvasAsset;
use cloud_terrastodon_excalidraw::CanvasAssetDigest;
use cloud_terrastodon_excalidraw::CanvasDocument;
use cloud_terrastodon_excalidraw::CanvasElement;
use cloud_terrastodon_excalidraw::CanvasImageCrop;
use cloud_terrastodon_excalidraw::ExcalidrawElementId;
use eframe::egui::Pos2;
use eyre::Result;
use eyre::eyre;

/// A crop stays attached to exactly one selected image. The original size
/// arrives with its first preview, even if detail has not been uploaded yet.
pub(super) struct CanvasCropMode {
    pub id: ExcalidrawElementId,
    pub digest: CanvasAssetDigest,
    pub source: Option<[u32; 2]>,
    reveal_on_layout: bool,
}

impl CanvasCropMode {
    pub fn target(doc: &CanvasDocument) -> Option<(&CanvasElement, CanvasAssetDigest)> {
        let (item, asset) = doc.crop_target()?;
        Some((item, *asset.digest()?))
    }

    pub fn source_size(&self, asset: &CanvasAsset) -> Result<[u32; 2]> {
        self.source
            .filter(|_| asset.digest() == Some(&self.digest))
            .ok_or_else(|| eyre!("Wait for the original image dimensions before cropping"))
    }
}

impl CanvasEditor {
    pub fn start_crop(&mut self) -> bool {
        if self.busy || !self.can_start_input() {
            return false;
        }
        let Some((item, digest)) = CanvasCropMode::target(&self.doc) else {
            return false;
        };
        self.crop = Some(CanvasCropMode {
            id: item.id.clone(),
            digest,
            source: None,
            reveal_on_layout: true,
        });
        self.tool = CanvasTool::Select;
        self.clear_bend();
        self.find.dismiss();
        self.focus = true;
        true
    }

    /// The saved viewport may belong to a larger pane. Wait for the first
    /// measured layout of this crop toolbar, then let the user pan freely.
    pub fn reveal_crop(&mut self) -> Option<CanvasAction> {
        let mode = self.crop.as_mut()?;
        if !std::mem::take(&mut mode.reveal_on_layout) {
            return None;
        }
        let item = self.doc.selected()?;
        (!self.doc.viewport.bounds().intersects(item.visible_bounds())).then(|| {
            CanvasAction::Reveal {
                id: mode.id.clone(),
            }
        })
    }

    pub fn refresh_crop(&mut self, textures: &CanvasTextures) {
        let Some(crop) = self.crop.as_mut() else {
            return;
        };
        if self.busy
            || self.conflict.is_some()
            || self.tool != CanvasTool::Select
            || self.find.open
            || !CanvasCropMode::target(&self.doc)
                .is_some_and(|(e, d)| e.id == crop.id && d == crop.digest)
        {
            self.cancel_crop();
            return;
        }
        if let Some(size) = textures.resident(&crop.digest).and_then(|r| r.original) {
            crop.source = Some(size);
        } else if let Some(reason) = textures.error(&crop.digest) {
            self.cancel_crop();
            self.error = Some(format!(
                "Image unavailable for cropping. {reason} Use the image issue menu to retry."
            ));
        }
    }

    fn cancel_crop(&mut self) {
        self.crop = None;
        if matches!(self.gesture, Some(CanvasGesture::Crop(_))) {
            self.gesture = None;
        }
    }

    pub fn crop_press(&mut self, surface: &CanvasPainter, pos: Pos2) {
        let Some((mode, item)) = self.crop.as_ref().zip(self.doc.selected()) else {
            return;
        };
        let Some(handle) = CanvasCropHandle::at(surface, item, pos) else {
            self.crop = None;
            return;
        };
        if let Some(source) = mode.source {
            self.gesture = Some(CanvasGesture::Crop(Box::new(CanvasCropDrag {
                origin: pos,
                handle,
                source,
                preview: None,
            })));
        }
    }

    pub fn crop_dimensions(&self) -> Option<String> {
        let source = self.crop.as_ref()?.source?;
        let item = self.doc.selected()?;
        let preview = self
            .gesture
            .as_ref()
            .and_then(|g| g.preview(&self.doc, item));
        let b = CanvasImageCrop::pixels(preview.as_ref().unwrap_or(item), source);
        Some(format!("{:.0} × {:.0} px", b.width, b.height))
    }
}
