use super::CanvasRaster;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use image::Limits;
use png::BitDepth;
use png::ColorType;
use png::Decoder;
use png::Encoder;
use png::Info;
use png::Reader;
use std::collections::HashMap;
use std::io::BufRead;
use std::io::Cursor;
use std::io::Seek;

/// An exact mapping between byte indices and RGBA pixels in a static PNG.
/// No color reduction or quantization. RGB under transparent pixels matters.
pub(super) struct CanvasPngPalette {
    entries: [[u8; 4]; 256],
    len: usize,
}

impl CanvasPngPalette {
    fn empty() -> Self {
        Self {
            entries: [[0, 0, 0, 255]; 256],
            len: 0,
        }
    }

    /// Try an eight-bit index per pixel for screenshots with flat colors.
    /// Probe widely before allocating the index plane so photographs can
    /// take the ordinary true-color path almost immediately.
    fn indices(&mut self, image: &CanvasRaster) -> Option<Vec<u8>> {
        let pixels = image.bytes().as_chunks::<4>().0;
        let mut colors = HashMap::with_capacity(self.entries.len());
        // A dithered image can change color at every pixel. Avoid a full
        // map lookup on each transition. Collisions only cost a lookup
        // because a hit must match all four original channels.
        let mut recent = [0u8; 4096];
        let mut index = |color: [u8; 4]| -> Option<u8> {
            let slot = (u32::from_le_bytes(color).wrapping_mul(0x9e37_79b9) >> 20) as usize;
            let cached = recent[slot];
            if self.len != 0 && self.entries[usize::from(cached)] == color {
                return Some(cached);
            }
            let i = if let Some(&i) = colors.get(&color) {
                i
            } else {
                let i = u8::try_from(self.len).ok()?;
                self.entries[self.len] = color;
                self.len += 1;
                colors.insert(color, i);
                i
            };
            recent[slot] = i;
            Some(i)
        };
        for &color in pixels.iter().step_by((pixels.len() / 4096).max(1)) {
            index(color)?;
        }
        let mut indices = vec![0; pixels.len()];
        let width = image.size()[0] as usize;
        let mut previous = *pixels.first()?;
        let mut value = index(previous)?;
        for (y, row) in pixels.chunks_exact(width).enumerate() {
            let offset = y * width;
            if y > 0 && row == &pixels[offset - width..offset] {
                indices.copy_within(offset - width..offset, offset);
                continue;
            }
            for (&color, dest) in row.iter().zip(&mut indices[offset..]) {
                if color != previous {
                    value = index(color)?;
                    previous = color;
                }
                *dest = value;
            }
        }
        Some(indices)
    }

    pub fn encode(image: &CanvasRaster) -> Result<Option<Vec<u8>>> {
        let mut palette = Self::empty();
        let Some(indices) = palette.indices(image) else {
            return Ok(None);
        };
        let mut rgb = Vec::with_capacity(palette.len * 3);
        let mut alpha = Vec::with_capacity(palette.len);
        for entry in &palette.entries[..palette.len] {
            rgb.extend_from_slice(&entry[..3]);
            alpha.push(entry[3]);
        }
        let mut bytes = Vec::new();
        let [width, height] = image.size();
        let mut encoder = Encoder::new(&mut bytes, width, height);
        encoder.set_color(ColorType::Indexed);
        encoder.set_depth(BitDepth::Eight);
        encoder.set_palette(rgb);
        if let Some(last) = alpha.iter().rposition(|&a| a != 255) {
            alpha.truncate(last + 1);
            encoder.set_trns(alpha);
        }
        encoder.set_compression(png::Compression::Fast);
        encoder.set_filter(png::Filter::Sub);
        let mut writer = encoder.write_header()?;
        writer.write_image_data(&indices)?;
        writer.finish()?;
        Ok(Some(bytes))
    }

    /// Packed, interlaced and animated files use the general decoder.
    pub fn read(info: &Info<'_>) -> Option<Self> {
        if info.color_type != ColorType::Indexed
            || info.bit_depth != BitDepth::Eight
            || info.interlaced
            || info.animation_control.is_some()
        {
            return None;
        }
        let mut palette = Self::empty();
        let (colors, tail) = info.palette.as_deref()?.as_chunks::<3>();
        let alpha = info.trns.as_deref().unwrap_or_default();
        if colors.is_empty()
            || colors.len() > palette.entries.len()
            || !tail.is_empty()
            || alpha.len() > colors.len()
        {
            return None;
        }
        palette.len = colors.len();
        for (entry, color) in palette.entries.iter_mut().zip(colors) {
            entry[..3].copy_from_slice(color);
        }
        for (entry, &a) in palette.entries.iter_mut().zip(alpha) {
            entry[3] = a;
        }
        Some(palette)
    }

    /// Expand just one row. The strip exporter keeps its bounded row buffers
    /// and the ordinary decoder can write directly into its final allocation.
    pub fn read_row(
        &self,
        reader: &mut Reader<impl BufRead + Seek>,
        output: &mut [u8],
    ) -> Result<()> {
        let row = reader
            .next_row()?
            .ok_or_else(|| eyre!("Truncated indexed PNG"))?;
        self.expand(row.data(), output)
    }

    fn expand(&self, indices: &[u8], output: &mut [u8]) -> Result<()> {
        let (dest, tail) = output.as_chunks_mut::<4>();
        ensure!(
            tail.is_empty() && dest.len() == indices.len(),
            "Invalid indexed PNG row"
        );
        let colors = &self.entries[..self.len];
        for (pixel, &i) in dest.iter_mut().zip(indices) {
            let Some(&color) = colors.get(usize::from(i)) else {
                return Err(eyre!("Pixel index outside the PNG palette"));
            };
            *pixel = color;
        }
        Ok(())
    }

    pub fn decode(bytes: &[u8], mut limits: Limits) -> Result<Option<CanvasRaster>> {
        // This is just a fast dispatch check. The PNG decoder still validates
        // the complete file, including its header and palette.
        if !bytes.starts_with(b"\x89PNG\r\n\x1a\n")
            || bytes.get(24..26) != Some(&[BitDepth::Eight as u8, ColorType::Indexed as u8])
        {
            return Ok(None);
        }
        let mut decoder = Decoder::new(Cursor::new(bytes));
        decoder.set_ignore_text_chunk(true);
        decoder.set_ignore_iccp_chunk(true);
        let mut reader = decoder.read_info()?;
        let info = reader.info();
        let Some(palette) = Self::read(info) else {
            return Ok(None);
        };
        let (width, height) = (info.width, info.height);
        limits.reserve_buffer(width, height, image::ColorType::Rgba8)?;
        let stride = width as usize * 4;
        let mut output = vec![0; stride * height as usize];
        // Borrow the final, still unwritten scanline as scratch space.
        // This keeps the extra preview workers within their one RGBA
        // buffer allowance, including for extremely wide sources.
        let mut rows = output.chunks_exact_mut(stride);
        let last = rows
            .next_back()
            .ok_or_else(|| eyre!("Missing indexed PNG rows"))?;
        let indices = &mut last[..width as usize];
        let mut previous: Option<&[u8]> = None;
        for dest in rows {
            let row = reader
                .next_row()?
                .ok_or_else(|| eyre!("Truncated indexed PNG"))?;
            if let Some(rgba) = previous
                && row.data() == indices
            {
                dest.copy_from_slice(rgba);
            } else {
                palette.expand(row.data(), dest)?;
                indices.copy_from_slice(row.data());
                previous = Some(dest);
            }
        }
        palette.read_row(&mut reader, last)?;
        reader.finish()?;
        Ok(Some(CanvasRaster::from_rgba(width, height, output)?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::ImageFormat;

    #[test]
    fn all_palette_entries_round_trip_and_a_late_color_falls_back() -> Result<()> {
        let mut data = Vec::new();
        for n in 0..=255u8 {
            data.extend_from_slice(&[n, 72, 118, n]);
        }
        let mut raw = data.repeat(48);
        for extra in [false, true] {
            if extra {
                // Only the very last pixel introduces the 257th color.
                *raw.last_mut().unwrap() = 0;
            }
            let image = CanvasRaster::from_rgba(3072, 4, raw.clone())?;
            let bytes = image.png()?;
            assert_eq!(bytes, image.png()?);
            let indexed = CanvasPngPalette::decode(&bytes, Limits::default())?.is_some();
            assert_eq!(indexed, !extra);
            let (decoded, _) = CanvasRaster::decode(&bytes)?;
            assert!(decoded.bytes() == raw);
            let standard =
                image::load_from_memory_with_format(&bytes, ImageFormat::Png)?.into_rgba8();
            assert!(standard.as_raw() == &raw);
            assert!(CanvasRaster::decode(&bytes[..bytes.len() / 2]).is_err());
        }
        Ok(())
    }

    #[test]
    fn generated_png_omits_opaque_alpha_entries() -> Result<()> {
        for alpha in [255, 81] {
            let rgba = [[7, 22, 112, alpha], [65, 80, 144, 255]]
                .concat()
                .repeat(1024);
            let image = CanvasRaster::from_rgba(2048, 1, rgba.clone())?;
            let bytes = image.png()?;
            let reader = Decoder::new(Cursor::new(&bytes)).read_info()?;
            let expected = if alpha == 255 { None } else { Some(&[81][..]) };
            assert_eq!(reader.info().trns.as_deref(), expected);
            assert_eq!(CanvasRaster::decode(&bytes)?.0.bytes(), rgba);
        }
        Ok(())
    }

    #[test]
    fn repeated_index_rows_preserve_transparency_and_validate_later_changes() -> Result<()> {
        for index in [1, 2] {
            let mut bytes = Vec::new();
            let mut encoder = Encoder::new(&mut bytes, 2, 5);
            encoder.set_color(ColorType::Indexed);
            encoder.set_depth(BitDepth::Eight);
            encoder.set_palette([7, 0, 85, 161, 15, 84].as_slice());
            encoder.set_trns([0, 128].as_slice());
            let mut writer = encoder.write_header()?;
            writer.write_image_data(&[0, 1, 0, 1, index, 0, 1, 0, 0, 0])?;
            writer.finish()?;
            let decoded = CanvasRaster::decode(&bytes);
            if index == 1 {
                let a = [7, 0, 85, 0];
                let b = [161, 15, 84, 128];
                assert_eq!(
                    decoded?.0.bytes().as_chunks::<4>().0,
                    [a, b, a, b, b, a, b, a, a, a]
                );
            } else {
                assert!(decoded.is_err());
            }
        }
        Ok(())
    }

    #[test]
    fn missing_alpha_defaults_to_opaque_and_bad_indices_are_rejected() -> Result<()> {
        for last in [1, 2] {
            let mut bytes = Vec::new();
            let mut encoder = Encoder::new(&mut bytes, 2, 1);
            encoder.set_color(ColorType::Indexed);
            encoder.set_depth(BitDepth::Eight);
            encoder.set_palette([3, 41, 120, 117, 38, 90].as_slice());
            encoder.set_trns([81].as_slice());
            let mut writer = encoder.write_header()?;
            writer.write_image_data(&[0, last])?;
            writer.finish()?;
            let decoded = CanvasRaster::decode(&bytes);
            if last == 1 {
                assert_eq!(decoded?.0.bytes(), [3, 41, 120, 81, 117, 38, 90, 255]);
            } else {
                assert!(decoded.is_err());
            }
        }
        Ok(())
    }
}
