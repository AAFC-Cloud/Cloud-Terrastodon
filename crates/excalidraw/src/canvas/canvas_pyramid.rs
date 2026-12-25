use super::CanvasImageLevel;
use super::CanvasRaster;
use super::canvas_publish::publish_atomic;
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
    pub original: [u32; 2],
    pub preview: CanvasRaster,
    pub detail: Option<CanvasRaster>,
}

impl CanvasPyramid {
    const MAGIC: &[u8; 8] = b"CTMIP002";
    pub const DIRECTORY: &str = "mip-v2";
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
        Self {
            original: image.size(),
            preview,
            detail,
        }
    }

    // A seek reads only the desired raw level and its checksum. A full
    // file read would defeat inexpensive zoomed-out rendering. The optional
    // PNG detail already has per-chunk error detection.
    fn write_block(file: &mut impl Write, bytes: &[u8]) -> Result<()> {
        file.write_all(bytes)?;
        file.write_all(blake3::hash(bytes).as_bytes())?;
        Ok(())
    }

    fn read_block(file: &mut impl Read, bytes: &mut [u8]) -> Result<()> {
        file.read_exact(bytes)?;
        let mut stored = [0; blake3::OUT_LEN];
        file.read_exact(&mut stored)?;
        ensure!(
            blake3::hash(bytes).as_bytes() == &stored,
            "Damaged canvas preview"
        );
        Ok(())
    }

    fn level_bytes([width, height]: [u32; 2]) -> u64 {
        u64::from(width) * u64::from(height) * 4 + blake3::OUT_LEN as u64
    }

    /// Store the source dimensions. Two different images can both have a
    /// 512-pixel first level while only one of them needs more detail.
    pub fn write(&self, path: &Path, replace: bool) -> Result<()> {
        let first = self.preview.size();
        publish_atomic(path, replace, |file| {
            file.write_all(Self::MAGIC)?;
            let header = self.original.map(u32::to_le_bytes);
            Self::write_block(file, header.as_flattened())?;
            Self::write_block(file, self.preview.bytes())?;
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
                    Self::write_block(file, next.bytes())?;
                    reduced = Some(next);
                }
            }
            if let Some(detail) = &self.detail {
                file.write_all(&detail.png()?)?;
            }
            Ok(())
        })
    }

    /// A raster between 513 and 1024 pixels is itself the full detail
    /// level. Return None in that case. There is no redundant second PNG.
    pub fn read(path: &Path, side: u32) -> Result<Option<CanvasImageLevel>> {
        let mut file = File::open(path)?;
        let mut magic = [0; 8];
        file.read_exact(&mut magic)?;
        ensure!(&magic == Self::MAGIC, "Invalid preview format");
        let mut header = [[0; 4]; 2];
        Self::read_block(&mut file, header.as_flattened_mut())?;
        let original = header.map(u32::from_le_bytes);
        ensure!(!original.contains(&0), "Invalid source dimensions");
        // Compute each downsample in write order so thin images round
        // identically. Never allocate a buffer sized by a source header.
        let detail_size = CanvasRaster::dimensions(original, Self::DETAIL_SIDE);
        let dimensions = CanvasRaster::dimensions(detail_size, CanvasRaster::PREVIEW_SIDE);
        let long = original[0].max(original[1]);
        let detail = side == Self::DETAIL_SIDE && long > CanvasRaster::PREVIEW_SIDE;
        if detail && long <= Self::DETAIL_SIDE {
            return Ok(None);
        }
        let mut offset = file.stream_position()?;
        let mut size = dimensions;
        let mut level = CanvasRaster::PREVIEW_SIDE;
        let desired = if detail { 32 } else { side.max(32) };
        while level > desired && size[0].max(size[1]) > 32 {
            level /= 2;
            let target = CanvasRaster::dimensions(dimensions, level);
            if target != size {
                offset += Self::level_bytes(size);
                size = target;
            }
        }
        let [w, h] = size;
        if detail {
            file.seek(SeekFrom::Start(offset + Self::level_bytes(size)))?;
            let mut reader = ImageReader::with_format(BufReader::new(file), ImageFormat::Png);
            let mut limits = Limits::default();
            limits.max_image_width = Some(Self::DETAIL_SIDE);
            limits.max_image_height = Some(Self::DETAIL_SIDE);
            limits.max_alloc = Some(16 * 1024 * 1024);
            reader.limits(limits);
            let pixels = reader.decode()?.into_rgba8();
            let (w, h) = pixels.dimensions();
            ensure!([w, h] == detail_size, "Unexpected detail dimensions");
            return Ok(Some(CanvasImageLevel {
                side,
                pixels: CanvasRaster::from_rgba(w, h, pixels.into_raw())?,
                original: Some(original),
                decoded_source: false,
            }));
        }
        file.seek(SeekFrom::Start(offset))?;
        let mut bytes = vec![0; (w * h * 4) as usize];
        Self::read_block(&mut file, &mut bytes)?;
        Ok(Some(CanvasImageLevel {
            side,
            pixels: CanvasRaster::from_rgba(w, h, bytes)?.downsample(side),
            original: Some(original),
            decoded_source: false,
        }))
    }
}
