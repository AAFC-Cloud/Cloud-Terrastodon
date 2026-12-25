use super::canvas_texture::CanvasTexture;
use crate::background_load;
use cloud_terrastodon_excalidraw::CanvasAssets;
use cloud_terrastodon_excalidraw::CanvasDocument;
use cloud_terrastodon_excalidraw::CanvasRaster;
use cloud_terrastodon_excalidraw::CanvasViewport;
use eframe::egui::Context;
use eframe::egui::TextureHandle;
use eframe::egui::TextureId;
use eframe::egui::TextureOptions;
use eyre::Result;
use std::collections::BTreeMap;
use std::collections::HashMap;
use std::sync::mpsc::Receiver;

type Pending = (String, Option<Receiver<Result<CanvasTexture>>>);
type Resident = (u32, u64, TextureHandle);

/// One shared texture per distinct source across tabs and Overview. At most
/// three jobs can own decoded buffers in addition to the resident textures.
/// All file reads, downsampling and color conversion run on blocking workers.
#[derive(Default)]
pub(super) struct CanvasTextures {
    loaded: HashMap<String, Resident>,
    pending: Vec<Pending>,
    failed: HashMap<String, String>,
    pub bytes: usize,
    pub uploads: u64,
    pub requests: u64,
    pub source_decodes: u64,
    tick: u64,
    upload_bytes: usize,
}

impl CanvasTextures {
    pub const BUDGET: usize = 128 * 1024 * 1024;
    const IN_FLIGHT: usize = 3;
    const PER_FRAME: usize = 8 * 1024 * 1024;

    pub fn get(&self, digest: &str) -> Option<TextureId> {
        self.loaded.get(digest).map(|entry| entry.2.id())
    }
    pub fn error(&self, digest: &str) -> Option<&str> {
        self.failed.get(digest).map(String::as_str)
    }
    pub fn retry(&mut self) {
        self.failed.clear();
    }

    /// Bound the total requested pixels as a group. Without this a dense
    /// view can evict the first visible screenshot while loading the last.
    fn plan(
        doc: &CanvasDocument,
        view: CanvasViewport,
        ppp: f32,
        max_side: usize,
    ) -> BTreeMap<&str, (u32, bool)> {
        let mut plan = BTreeMap::<&str, (u32, bool)>::new();
        let visible = view.bounds();
        let ceiling = 1u32 << max_side.clamp(1, 4096).ilog2();
        for item in &doc.drawing().elements {
            let Some(file) = item.file_id.as_deref() else {
                continue;
            };
            if !item.visible_bounds().intersects(visible) {
                continue;
            }
            let Some(asset) = doc.scene().asset(file) else {
                continue;
            };
            let Some(key) = asset.digest() else {
                continue;
            };
            let source = item.image_source_bounds();
            let pixels = source.width.max(source.height) * view.zoom * f64::from(ppp);
            let side = (pixels.ceil().max(1.) as u32)
                .min(ceiling)
                .next_power_of_two();
            let size = plan.entry(key).or_insert((side, asset.is_svg()));
            size.0 = size.0.max(side);
        }
        loop {
            let bytes = plan
                .values()
                .map(|(n, _)| u64::from(*n) * u64::from(*n) * 4)
                .sum::<u64>();
            if bytes <= Self::BUDGET as u64 {
                break;
            }
            let Some(largest) = plan.values().map(|v| v.0).max().filter(|n| *n > 1) else {
                break;
            };
            for (side, _) in plan.values_mut() {
                if *side == largest {
                    *side /= 2;
                }
            }
        }
        plan
    }

    pub fn prepare(
        &mut self,
        ctx: &Context,
        assets: &CanvasAssets,
        doc: &CanvasDocument,
        view: CanvasViewport,
    ) {
        let tick = ctx.cumulative_pass_nr();
        if self.tick != tick {
            self.tick = tick;
            self.upload_bytes = 0;
        }
        let plan = Self::plan(
            doc,
            view,
            ctx.pixels_per_point(),
            ctx.input(|i| i.max_texture_side),
        );
        for &key in plan.keys() {
            if let Some(entry) = self.loaded.get_mut(key) {
                entry.1 = tick;
            }
        }
        self.receive(ctx);
        // Prefer filling visible gaps before sharpening items that already
        // have a usable preview. No extra read when the source is uncached.
        for first in [true, false] {
            for (&key, &(side, svg)) in &plan {
                if self.pending.len() >= Self::IN_FLIGHT {
                    return;
                }
                if self.loaded.contains_key(key) == first
                    || self.failed.contains_key(key)
                    || self.pending.iter().any(|(k, _)| k == key)
                {
                    continue;
                }
                if let Some((loaded, _, texture)) = self.loaded.get(key)
                    && *loaded >= side
                    && (*loaded == side
                        || self.bytes < Self::BUDGET * 3 / 4
                        || texture.size().iter().all(|&n| n <= side as usize))
                {
                    continue;
                }
                let digest = key.to_owned();
                let source = assets.clone();
                self.requests += 1;
                let work = background_load::launch_context(ctx, move || {
                    let level = if first {
                        source.first_raster(&digest, svg, side)?
                    } else {
                        source.raster(&digest, svg, side)?
                    };
                    Ok(CanvasTexture::from(level))
                });
                self.pending.push((key.to_owned(), Some(work)));
            }
        }
    }

    #[cfg(test)]
    pub fn settled(&self) -> bool {
        self.pending.is_empty()
    }

    fn receive(&mut self, ctx: &Context) {
        let mut index = 0;
        while index < self.pending.len() {
            if self.upload_bytes >= Self::PER_FRAME {
                ctx.request_repaint();
                return;
            }
            let Some(result) = background_load::receive(&mut self.pending[index].1) else {
                index += 1;
                continue;
            };
            let (key, _) = self.pending.swap_remove(index);
            let CanvasTexture {
                pixels,
                side,
                decoded,
            } = match result {
                Ok(pixels) => pixels,
                Err(e) => {
                    if self.failed.len() >= 512 {
                        self.failed.clear();
                    }
                    self.failed.insert(key, format!("{e:#}"));
                    continue;
                }
            };
            self.source_decodes += u64::from(decoded);
            let handle = ctx.load_texture(
                format!("canvas-{key}-{side}"),
                pixels,
                TextureOptions::LINEAR,
            );
            self.upload_bytes += handle.byte_size();
            self.uploads += 1;
            self.retain_texture(key, side, handle);
        }
    }

    pub fn accept_preview(&mut self, key: &str, texture: TextureHandle) {
        let side = CanvasRaster::PREVIEW_SIDE;
        if self.loaded.get(key).is_some_and(|entry| entry.0 >= side) {
            return;
        }
        self.retain_texture(key.to_owned(), side, texture);
    }

    fn retain_texture(&mut self, key: String, side: u32, handle: TextureHandle) {
        let required = handle.byte_size();
        if let Some((_, _, texture)) = self.loaded.remove(&key) {
            self.bytes -= texture.byte_size();
        }
        while self.bytes + required > Self::BUDGET {
            let Some(oldest) = self
                .loaded
                .iter()
                .min_by_key(|(_, (_, when, texture))| {
                    (*when, std::cmp::Reverse(texture.byte_size()))
                })
                .map(|(k, _)| k.clone())
            else {
                break;
            };
            if let Some((_, _, texture)) = self.loaded.remove(&oldest) {
                self.bytes -= texture.byte_size();
            }
        }
        self.bytes += required;
        self.loaded.insert(key, (side, self.tick, handle));
    }
}
