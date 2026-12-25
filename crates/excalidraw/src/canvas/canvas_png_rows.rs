use super::CanvasElement;
use super::CanvasRect;
use super::canvas_png_palette::CanvasPngPalette;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use png::BitDepth;
use png::ColorType;
use png::Decoder;
use png::Reader;
use resvg::tiny_skia::Pixmap;
use resvg::tiny_skia::PixmapPaint;
use resvg::tiny_skia::PixmapRef;
use resvg::tiny_skia::Transform;
use std::io::Cursor;
use teamy_cancellation::CancellationScope;

/// A native-size clipboard PNG can feed consecutive output strips from one
/// decoder. Keep the verified compressed original and a few scanlines, never
/// a decoded full-size bitmap per visible column.
pub(super) struct CanvasPngRows {
    reader: Reader<Cursor<Vec<u8>>>,
    palette: Option<CanvasPngPalette>,
    row: Vec<u8>,
    source: usize,
    left: usize,
    top: i64,
    next: u32,
    pub cost: usize,
}

impl CanvasPngRows {
    /// Restrict direct copies to integer-aligned RGBA or indexed pixels.
    /// Crops, transforms and animations use the normal renderer.
    /// Falling outside the reader budget changes only the rendering path.
    pub fn open(
        bytes: &[u8],
        item: &CanvasElement,
        pixels: CanvasRect,
        available: usize,
    ) -> Result<Option<Self>> {
        if item.angle != 0.
            || item.opacity != 1.
            || item.uv != [[0., 0.], [1., 1.]]
            || !bytes.starts_with(b"\x89PNG\r\n\x1a\n")
        {
            return Ok(None);
        }
        let CanvasRect {
            x,
            y,
            width: w,
            height: h,
        } = pixels;
        if [x, y, w, h].iter().any(|n| n.fract() != 0.) {
            return Ok(None);
        }
        // Reserve the encoded data, row buffers and a conservative allowance
        // for the deflate window and reader state. Never retain text or ICC.
        let stride = (w as usize).saturating_mul(4);
        let cost = bytes
            .len()
            .saturating_add(256 * 1024)
            .saturating_add(stride.saturating_mul(6));
        if cost > available {
            return Ok(None);
        }
        let mut decoder = Decoder::new(Cursor::new(bytes.to_vec()));
        decoder.set_ignore_text_chunk(true);
        decoder.set_ignore_iccp_chunk(true);
        let reader = decoder.read_info()?;
        let info = reader.info();
        let palette = CanvasPngPalette::read(info);
        if info.interlaced
            || info.animation_control.is_some()
            || (info.color_type != ColorType::Rgba && palette.is_none())
            || info.bit_depth != BitDepth::Eight
            || w != f64::from(info.width)
            || h != f64::from(info.height)
        {
            return Ok(None);
        }
        let left = x.max(0.) as usize;
        let start = (-x).max(0.) as usize;
        Ok(Some(Self {
            reader,
            palette,
            row: vec![0; stride],
            source: start.saturating_mul(4),
            left,
            top: y as i64,
            next: 0,
            cost,
        }))
    }

    /// Return true only while a later band needs this decoder.
    pub fn paint(
        &mut self,
        band: &mut Pixmap,
        top: u32,
        last: bool,
        scope: &CancellationScope,
    ) -> Result<bool> {
        let first = i64::from(top);
        let bottom = first + i64::from(band.height());
        let height = self.reader.info().height;
        let span = self
            .row
            .len()
            .saturating_sub(self.source)
            .min((band.width() as usize).saturating_sub(self.left) * 4);
        while self.next < height {
            let y = self.top + i64::from(self.next);
            if y >= bottom && !last {
                return Ok(true);
            }
            scope.bail_if_cancelled()?;
            if let Some(palette) = &self.palette {
                palette.read_row(&mut self.reader, &mut self.row)?;
            } else {
                ensure!(
                    self.reader.read_row(&mut self.row)?.is_some(),
                    "Truncated canvas PNG"
                );
            }
            self.next += 1;
            if span == 0 || !(first..bottom).contains(&y) {
                continue;
            }
            let row = (y - first) as usize;
            let src = &mut self.row[self.source..self.source + span];
            if src.as_chunks::<4>().0.iter().all(|p| p[3] == 255) {
                let offset = 4 * (row * band.width() as usize + self.left);
                band.data_mut()[offset..offset + src.len()].copy_from_slice(src);
            } else {
                // Keep the compositor's normal source-over rounding even for
                // a single translucent pixel, including over another image.
                premultiply(src);
                let line = PixmapRef::from_bytes(src, (src.len() / 4) as u32, 1)
                    .ok_or_else(|| eyre!("Invalid canvas PNG row"))?;
                band.draw_pixmap(
                    self.left as i32,
                    row as i32,
                    line,
                    &PixmapPaint::default(),
                    Transform::identity(),
                    None,
                );
            }
        }
        self.reader.finish()?;
        Ok(false)
    }
}

pub(super) fn premultiply(bytes: &mut [u8]) {
    for px in bytes.as_chunks_mut::<4>().0 {
        let a = u32::from(px[3]);
        if a != 255 {
            for value in &mut px[..3] {
                *value = ((u32::from(*value) * a + 127) / 255) as u8;
            }
        }
    }
}
