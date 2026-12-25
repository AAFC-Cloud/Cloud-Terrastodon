use super::CanvasRaster;
use super::canvas_assets::publish;
use eyre::Result;
use eyre::ensure;
use image::ImageFormat;
use image::ImageReader;
use image::Limits;
use std::fs::File;
use std::io::BufReader;
use std::io::Read;
use std::io::Seek;
use std::io::SeekFrom;
use std::io::Write;
use std::path::Path;

/// Stored levels are derived pixels only. The original is immutable and is
/// the sole source for an editable export or for a full-resolution render.
pub(super) struct CanvasPyramid {
    pub preview: CanvasRaster,
    pub detail: Option<CanvasRaster>,
}

impl CanvasPyramid {
    const MAGIC: &[u8; 8] = b"CTMIP001";
    pub const DETAIL_SIDE: u32 = 1024;

    pub fn new(image: &CanvasRaster) -> Self {
        let detail = image
            .size()
            .into_iter()
            .any(|n| n > Self::DETAIL_SIDE)
            .then(|| image.shrink(Self::DETAIL_SIDE));
        let preview = detail
            .as_ref()
            .unwrap_or(image)
            .shrink(CanvasRaster::PREVIEW_SIDE);
        Self { preview, detail }
    }

    /// Retain the existing seekable 512/256/128/64/32 layout. Older readers
    /// can ignore the optional high-DPI PNG at the end. Only a 1024 request
    /// needs to read or decompress it.
    pub fn write(&self, path: &Path, replace: bool) -> Result<()> {
        let first = self.preview.size();
        publish(path, replace, |file| {
            file.write_all(Self::MAGIC)?;
            for n in first {
                file.write_all(&n.to_le_bytes())?;
            }
            file.write_all(self.preview.bytes())?;
            let mut side = CanvasRaster::PREVIEW_SIDE;
            let mut reduced = None;
            while side > 32 {
                let level = reduced.as_ref().unwrap_or(&self.preview);
                if level.size().into_iter().all(|n| n <= 32) {
                    break;
                }
                side /= 2;
                let target = CanvasRaster::dimensions(first, side);
                if level.size() != target {
                    let next = level.reduce(target);
                    file.write_all(next.bytes())?;
                    reduced = Some(next);
                }
            }
            if let Some(detail) = &self.detail {
                file.write_all(&detail.png()?)?;
            }
            Ok(())
        })
    }

    pub fn read(path: &Path, side: u32) -> Result<CanvasRaster> {
        let mut file = File::open(path)?;
        let mut magic = [0; 8];
        file.read_exact(&mut magic)?;
        ensure!(&magic == Self::MAGIC, "Invalid preview format");
        let mut dimensions = [0; 2];
        for n in &mut dimensions {
            let mut bytes = [0; 4];
            file.read_exact(&mut bytes)?;
            *n = u32::from_le_bytes(bytes);
            ensure!(
                *n > 0 && *n <= CanvasRaster::PREVIEW_SIDE,
                "Invalid preview dimensions"
            );
        }
        let mut offset = 16;
        let mut size = dimensions;
        let mut level = CanvasRaster::PREVIEW_SIDE;
        // A smaller preview retains every pixel of the original. It has
        // no appended detail level, including on older library versions.
        let detail = side == Self::DETAIL_SIDE
            && dimensions
                .into_iter()
                .any(|n| n == CanvasRaster::PREVIEW_SIDE);
        let desired = if detail { 32 } else { side.max(32) };
        while level > desired && size[0].max(size[1]) > 32 {
            level /= 2;
            let target = CanvasRaster::dimensions(dimensions, level);
            if target != size {
                offset += u64::from(size[0] * size[1] * 4);
                size = target;
            }
        }
        let [w, h] = size;
        if detail {
            file.seek(SeekFrom::Start(offset + u64::from(w * h * 4)))?;
            let mut reader = ImageReader::with_format(BufReader::new(file), ImageFormat::Png);
            let mut limits = Limits::default();
            limits.max_image_width = Some(Self::DETAIL_SIDE);
            limits.max_image_height = Some(Self::DETAIL_SIDE);
            limits.max_alloc = Some(16 * 1024 * 1024);
            reader.limits(limits);
            let pixels = reader.decode()?.into_rgba8();
            let (w, h) = pixels.dimensions();
            ensure!(
                w.max(h) == Self::DETAIL_SIDE
                    && CanvasRaster::dimensions([w, h], CanvasRaster::PREVIEW_SIDE) == dimensions,
                "Unexpected detail dimensions"
            );
            return CanvasRaster::from_rgba(w, h, pixels.into_raw());
        }
        file.seek(SeekFrom::Start(offset))?;
        let mut bytes = vec![0; (w * h * 4) as usize];
        file.read_exact(&mut bytes)?;
        CanvasRaster::from_rgba(w, h, bytes)
    }
}
