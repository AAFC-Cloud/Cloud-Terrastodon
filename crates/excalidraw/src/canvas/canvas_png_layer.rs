use super::CanvasElement;
use super::CanvasRaster;
use super::CanvasRect;
use super::canvas_png_rows::CanvasPngRows;
use super::canvas_png_rows::premultiply;
use eyre::Result;
use eyre::eyre;
use resvg::tiny_skia::IntSize;
use resvg::tiny_skia::Pixmap;

/// Image work retained while a PNG export moves down the page. Every
/// variant shares the strip reader budget, including transformed images.
pub(super) enum CanvasPngLayer {
    Rows(Box<CanvasPngRows>),
    Bitmap { image: Pixmap, cost: usize },
    // The parsed tree has no predictable memory footprint. Keep the
    // verified source while rasterizing each portion at export resolution.
    Vector(Vec<u8>),
}

impl CanvasPngLayer {
    pub fn open(
        bytes: Vec<u8>,
        svg: bool,
        item: &CanvasElement,
        pixels: CanvasRect,
        available: usize,
    ) -> Result<Self> {
        if svg {
            return Ok(Self::Vector(bytes));
        }
        if let Some(reader) = CanvasPngRows::open(&bytes, item, pixels, available)? {
            return Ok(Self::Rows(Box::new(reader)));
        }
        let (raster, _) = CanvasRaster::decode(&bytes)?;
        drop(bytes);
        let side = pixels.width.max(pixels.height).ceil().max(1.) as u32;
        let cropped = raster.crop(item.uv).downsample(side);
        let [w, h] = cropped.size();
        let mut data = cropped.into_bytes();
        premultiply(&mut data);
        // Count the allocation, including any unused space in the decoder buffer.
        let cost = data.capacity();
        let image = IntSize::from_wh(w, h)
            .and_then(|size| Pixmap::from_vec(data, size))
            .ok_or_else(|| eyre!("Invalid source image"))?;
        Ok(Self::Bitmap { image, cost })
    }

    pub fn cost(&self) -> usize {
        match self {
            Self::Rows(reader) => reader.cost,
            Self::Bitmap { cost, .. } => *cost,
            Self::Vector(bytes) => bytes.capacity(),
        }
    }
}
