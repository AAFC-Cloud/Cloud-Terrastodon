use super::CanvasArrowheadShape;
use super::CanvasAssets;
use super::CanvasCard;
use super::CanvasDashPattern;
use super::CanvasDocument;
use super::CanvasElement;
use super::CanvasElementKind;
use super::CanvasExportOptions;
use super::CanvasExportRegion;
use super::CanvasImageMime;
use super::CanvasRaster;
use super::CanvasRect;
use super::CanvasTextAlign;
use super::CanvasTypeface;
use super::EmbeddedScene;
use super::canvas_glyphs::CanvasGlyphs;
use super::canvas_png_layer::CanvasPngLayer;
use super::canvas_rgba;
use base64::engine::general_purpose::STANDARD;
use base64::write::EncoderWriter;
use eyre::Context;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use image::ColorType;
use image::Limits;
use image::codecs::png::PngDecoder;
use resvg::tiny_skia::Color;
use resvg::tiny_skia::FillRule;
use resvg::tiny_skia::FilterQuality;
use resvg::tiny_skia::Mask;
use resvg::tiny_skia::PathBuilder;
use resvg::tiny_skia::Pixmap;
use resvg::tiny_skia::PixmapPaint;
use resvg::tiny_skia::Rect;
use resvg::tiny_skia::Transform;
use resvg::usvg::WriteOptions;
#[cfg(test)]
use std::cell::Cell;
use std::cell::OnceCell;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::io::BufWriter;
use std::io::Cursor;
use std::io::Write;
use std::ops::Range;
use teamy_cancellation::CancellationScope;

impl CanvasAssets {
    /// The clipboard accepts one contiguous RGBA buffer. Share the same
    /// bounds, layer filter and compositor as static PNG export. Fall back
    /// to the full drawing only when the user has made no selection.
    pub fn clipboard_image(
        &self,
        doc: &CanvasDocument,
        scope: &CancellationScope,
    ) -> Result<CanvasRaster> {
        ensure!(!doc.drawing().elements.is_empty(), "The drawing is empty");
        let options = CanvasExportOptions {
            region: if doc.selection.is_empty() {
                CanvasExportRegion::All
            } else {
                CanvasExportRegion::Selection
            },
            ..Default::default()
        };
        let render = CanvasRender::new(doc, self, options)?;
        let [w, h] = render.size;
        Limits::default()
            .reserve_buffer(w, h, ColorType::Rgba8)
            .wrap_err(
                "Too large for a clipboard image. Select fewer elements or export a PNG file.",
            )?;
        scope.bail_if_cancelled()?;
        let mut available = BAND_BYTES as usize;
        let pixels = render.paint_band(0..h, &mut HashMap::new(), &mut available, scope)?;
        // A file export returns a warning with any text substitutions.
        // A clipboard write has no receipt, so leave the clipboard intact.
        if let Some(ch) = render.missing_glyph.get() {
            return Err(eyre!(
                "Copy as PNG could not draw U+{:04X}. Export SVG to keep the text or PNG to allow substitutions.",
                *ch as u32
            ));
        }
        CanvasRaster::from_rgba(w, h, pixels.take())
    }
}

const BAND_BYTES: u32 = 64 * 1024 * 1024;

/// Static views always use the source assets. Each PNG band has a bounded
/// output buffer and visits only layers intersecting that portion of the view.
pub(super) struct CanvasRender<'a> {
    #[cfg(test)]
    source_reads: Cell<usize>,
    pub missing_glyph: OnceCell<char>,
    assets: &'a CanvasAssets,
    doc: &'a CanvasDocument,
    items: Vec<&'a CanvasElement>,
    bounds: CanvasRect,
    size: [u32; 2],
    scale: f64,
    embed_scene: bool,
}

impl<'a> CanvasRender<'a> {
    pub fn new(
        doc: &'a CanvasDocument,
        assets: &'a CanvasAssets,
        options: CanvasExportOptions,
    ) -> Result<Self> {
        let frame = options.output_view(doc)?;
        Ok(Self {
            #[cfg(test)]
            source_reads: Cell::new(0),
            missing_glyph: OnceCell::new(),
            assets,
            doc,
            items: doc
                .drawing()
                .elements_for(options.region.layers(doc))
                .collect(),
            bounds: frame.bounds(),
            size: frame.size.map(|d| d.ceil() as u32),
            scale: frame.zoom,
            embed_scene: options.embed_scene,
        })
    }

    pub fn svg(&self, out: impl Write, scope: &CancellationScope) -> Result<()> {
        let mut out = BufWriter::new(out);
        let [w, h] = self.size;
        let b = self.bounds;
        let background = rgba(self.background());
        writeln!(
            out,
            r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="{w}" height="{h}" viewBox="{} {} {} {}" preserveAspectRatio="none">"#,
            b.x, b.y, b.width, b.height
        )?;
        if self.embed_scene {
            writeln!(
                out,
                "{}",
                EmbeddedScene::svg_metadata(
                    &self.doc.scene().portable_json(self.assets, Some(scope))?
                )?
            )?;
        }
        writeln!(
            out,
            r#"<rect x="{}" y="{}" width="{}" height="{}" fill="{background}"/>"#,
            b.x, b.y, b.width, b.height
        )?;
        for &item in &self.items {
            scope.bail_if_cancelled()?;
            if !item.visible_bounds().intersects(b) {
                continue;
            }
            if item.kind == CanvasElementKind::Image {
                if self.image_pixels(item).is_some() {
                    self.svg_image(item, &mut out)?;
                }
            } else {
                out.write_all(vector(item, None, &background)?.as_bytes())?;
            }
        }
        writeln!(out, "</svg>")?;
        out.flush()?;
        Ok(())
    }

    /// Project once into the same coordinates used by the native PNG
    /// reader. A zero-area imported image remains in editable metadata.
    fn pixels(&self, bounds: CanvasRect) -> CanvasRect {
        CanvasRect {
            x: (bounds.x - self.bounds.x) * self.scale,
            y: (bounds.y - self.bounds.y) * self.scale,
            width: bounds.width * self.scale,
            height: bounds.height * self.scale,
        }
    }

    fn image_pixels(&self, item: &CanvasElement) -> Option<CanvasRect> {
        let pixels = self.pixels(item.bounds);
        (pixels.width as f32 > 0. && pixels.height as f32 > 0.).then_some(pixels)
    }

    fn source(&self, item: &CanvasElement) -> Result<(Vec<u8>, bool)> {
        #[cfg(test)]
        self.source_reads.update(|count| count + 1);
        let asset = item
            .file_id
            .as_deref()
            .and_then(|id| self.doc.scene().asset(id))
            .ok_or_else(|| eyre!("Missing original for image {}", item.id.0))?;
        let digest = asset
            .digest()
            .ok_or_else(|| eyre!("Unsupported image data on {}", item.id.0))?;
        Ok((self.assets.read(digest)?, asset.is_svg()))
    }

    fn svg_image(&self, item: &CanvasElement, mut out: impl Write) -> Result<()> {
        let (bytes, svg) = self.source(item)?;
        let (mime, bytes) = if svg {
            // Only emit parsed vector content. Never embed scripts, file
            // references or arbitrary markup from an imported SVG.
            (
                CanvasImageMime::Svg,
                CanvasRaster::tree(&bytes)?
                    .to_string(&WriteOptions::default())
                    .into_bytes(),
            )
        } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n")
            && !PngDecoder::new(Cursor::new(&bytes))?.is_apng()?
        {
            (CanvasImageMime::Png, bytes)
        } else if bytes.starts_with(b"\xff\xd8\xff") {
            (CanvasImageMime::Jpeg, bytes)
        } else {
            // Use static, widely supported pixels even for animation and
            // icon containers. Only editable exports keep the original bytes.
            let (pixels, _) = CanvasRaster::decode(&bytes)?;
            (CanvasImageMime::Png, pixels.png()?)
        };
        let b = item.bounds;
        let [cx, cy] = b.center();
        let [[u, v], [r, t]] = item.uv;
        let (fx, fy) = ((r - u).signum(), (t - v).signum());
        let src = item.image_source_bounds();
        write!(
            out,
            r#"<g opacity="{}" transform="translate({cx} {cy}) rotate({}) scale({fx} {fy}) translate({} {})"><svg x="{}" y="{}" width="{}" height="{}" overflow="hidden"><image x="{}" y="{}" width="{}" height="{}" preserveAspectRatio="none" xlink:href="data:{mime};base64,"#,
            item.opacity,
            item.angle.to_degrees(),
            -cx,
            -cy,
            b.x,
            b.y,
            b.width,
            b.height,
            src.x - b.x,
            src.y - b.y,
            src.width,
            src.height
        )?;
        let mut base64 = EncoderWriter::new(&mut out, &STANDARD);
        base64.write_all(&bytes)?;
        base64.finish()?;
        drop(base64);
        writeln!(out, r#""/></svg></g>"#)?;
        Ok(())
    }

    pub fn png(&self, out: impl Write, scope: &CancellationScope) -> Result<()> {
        let w = self.size[0];
        // Downstream PNG filters and the compositor need complete scanlines.
        ensure!(
            w <= BAND_BYTES / 4,
            "Output scanline exceeds 64 MiB. Reduce the export scale or use SVG."
        );
        self.write_png(out, BAND_BYTES / (w * 4), BAND_BYTES as usize, scope)
    }

    fn write_png(
        &self,
        out: impl Write,
        height: u32,
        mut available: usize,
        scope: &CancellationScope,
    ) -> Result<()> {
        let [w, h] = self.size;
        let mut encoder = png::Encoder::new(out, w, h);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::Fast);
        encoder.set_filter(png::Filter::Sub);
        if self.embed_scene {
            let (keyword, text) = EmbeddedScene::png_metadata(
                &self.doc.scene().portable_json(self.assets, Some(scope))?,
            )?;
            encoder.add_text_chunk(keyword, text)?;
        }
        let mut writer = encoder.write_header()?;
        let mut stream = writer.stream_writer_with_size(64 * 1024)?;
        // One shared allowance for retained image data and decoder state.
        // If a source cannot fit, render this strip and release it immediately.
        let mut layers = HashMap::<usize, CanvasPngLayer>::new();
        for top in (0..h).step_by(height as usize) {
            scope.bail_if_cancelled()?;
            let rows = height.min(h - top);
            let band = self.paint_band(top..top + rows, &mut layers, &mut available, scope)?;
            stream.write_all(band.data())?;
        }
        stream.finish()?;
        writer.finish()?;
        Ok(())
    }

    fn paint_band(
        &self,
        scanlines: Range<u32>,
        layers: &mut HashMap<usize, CanvasPngLayer>,
        available: &mut usize,
        scope: &CancellationScope,
    ) -> Result<Pixmap> {
        let [w, h] = self.size;
        let top = scanlines.start;
        let rows = scanlines.end - top;
        let pixels = self.background();
        let [r, g, b, a] = pixels;
        let background = rgba(pixels);
        let mut band =
            Pixmap::new(w, rows).ok_or_else(|| eyre!("Could not allocate output band"))?;
        band.fill(Color::from_rgba8(r, g, b, a));
        let view = CanvasRect {
            x: self.bounds.x,
            y: self.bounds.y + f64::from(top) / self.scale,
            width: f64::from(w) / self.scale,
            height: f64::from(rows) / self.scale,
        };
        for (index, &item) in self.items.iter().enumerate() {
            scope.bail_if_cancelled()?;
            if item.kind == CanvasElementKind::Image {
                let Some(pixels) = self.image_pixels(item) else {
                    continue;
                };
                // Use one half-open pixel interval for admission and
                // retention. A world-space intersection can round to the
                // other side of a strip edge or include a touching edge.
                let coverage = if item.angle == 0. {
                    pixels
                } else {
                    self.pixels(item.visible_bounds())
                };
                let [right, bottom] = coverage.end();
                if bottom <= f64::from(top)
                    || coverage.y >= f64::from(top + rows)
                    || right <= 0.
                    || coverage.x >= f64::from(w)
                {
                    continue;
                }
                let mut layer = match layers.remove(&index) {
                    Some(layer) => {
                        *available += layer.cost();
                        layer
                    }
                    None => {
                        let (bytes, svg) = self.source(item)?;
                        CanvasPngLayer::open(bytes, svg, item, pixels, *available)?
                    }
                };
                let last = top + rows == h;
                let continues = !last && bottom > f64::from(top + rows);
                let retain = match &mut layer {
                    CanvasPngLayer::Rows(reader) => reader.paint(&mut band, top, last, scope)?,
                    CanvasPngLayer::Vector(bytes) => {
                        self.png_vector(&mut band, item, view, bytes)?;
                        continues
                    }
                    CanvasPngLayer::Bitmap { image, .. } => {
                        self.png_raster(&mut band, item, view, image);
                        continues
                    }
                };
                if retain && layer.cost() <= *available {
                    *available -= layer.cost();
                    layers.insert(index, layer);
                }
            } else if item.visible_bounds().intersects(view) {
                let xml = format!(
                    r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{rows}" viewBox="{} {} {} {}" preserveAspectRatio="none">{}</svg>"#,
                    view.x,
                    view.y,
                    view.width,
                    view.height,
                    vector(
                        item,
                        Some((view, self.scale, &self.missing_glyph)),
                        &background
                    )?
                );
                let tree = CanvasRaster::tree(xml.as_bytes())?;
                resvg::render(&tree, Transform::identity(), &mut band.as_mut());
            }
        }
        CanvasRaster::unpremultiply(band.data_mut());
        Ok(band)
    }

    fn png_raster(
        &self,
        band: &mut Pixmap,
        item: &CanvasElement,
        view: CanvasRect,
        image: &Pixmap,
    ) {
        let b = item.bounds;
        let [w, h] = [image.width(), image.height()];
        let [cx, cy] = b.center();
        let [[u, v], [r, t]] = item.uv;
        let sx = b.width * self.scale * (r - u).signum() / f64::from(w);
        let sy = b.height * self.scale * (t - v).signum() / f64::from(h);
        let transform = Transform::from_translate(-(w as f32) / 2., -(h as f32) / 2.)
            .post_scale(sx as f32, sy as f32)
            .post_rotate(item.angle.to_degrees() as f32)
            .post_translate(
                ((cx - view.x) * self.scale) as f32,
                ((cy - view.y) * self.scale) as f32,
            );
        let paint = PixmapPaint {
            opacity: item.opacity as f32,
            quality: FilterQuality::Bilinear,
            ..Default::default()
        };
        band.draw_pixmap(0, 0, image.as_ref(), &paint, transform, None);
    }

    /// Rasterize a vector directly into the portion of the output band
    /// covered by its rotated crop. A tiny crop must never allocate the
    /// full uncropped image at export scale. The mask clips the vector
    /// before compositing, so opacity applies once to the entire image.
    fn png_vector(
        &self,
        band: &mut Pixmap,
        item: &CanvasElement,
        view: CanvasRect,
        bytes: &[u8],
    ) -> Result<()> {
        let visible = item.visible_bounds();
        let [right, bottom] = visible.end();
        let x = ((visible.x - view.x) * self.scale).floor() as u32;
        let y = ((visible.y - view.y) * self.scale).floor() as u32;
        let w = (((right - view.x) * self.scale).ceil() as u32).min(band.width());
        let h = (((bottom - view.y) * self.scale).ceil() as u32).min(band.height());
        if w <= x || h <= y {
            return Ok(());
        }
        let (w, h) = (w - x, h - y);
        let mut layer =
            Pixmap::new(w, h).ok_or_else(|| eyre!("Could not allocate vector layer"))?;
        let mut mask = Mask::new(w, h).ok_or_else(|| eyre!("Could not allocate vector clip"))?;

        // Work relative to the center of the cropped element. Both the clip
        // and the original turn around this point, including when mirrored.
        let [cx, cy] = item.bounds.center();
        let target = Transform::from_rotate(item.angle.to_degrees() as f32).post_translate(
            ((cx - view.x) * self.scale - f64::from(x)) as f32,
            ((cy - view.y) * self.scale - f64::from(y)) as f32,
        );
        let width = (item.bounds.width * self.scale) as f32;
        let height = (item.bounds.height * self.scale) as f32;
        let rect = Rect::from_xywh(-0.5 * width, -0.5 * height, width, height)
            .ok_or_else(|| eyre!("Invalid vector bounds on image {}", item.id.0))?;
        mask.fill_path(
            &PathBuilder::from_rect(rect),
            FillRule::Winding,
            true,
            target,
        );

        let tree = CanvasRaster::tree(bytes)?;
        let size = tree.size();
        let [[u, v], [r, t]] = item.uv;
        let transform = Transform::from_translate(
            -0.5 * (u + r) as f32 * size.width(),
            -0.5 * (v + t) as f32 * size.height(),
        )
        .post_scale(
            width / ((r - u) as f32 * size.width()),
            height / ((t - v) as f32 * size.height()),
        )
        .post_concat(target);
        ensure!(
            transform.is_valid(),
            "Invalid vector transform on image {}",
            item.id.0
        );
        resvg::render(&tree, transform, &mut layer.as_mut());
        layer.apply_mask(&mask);
        let paint = PixmapPaint {
            opacity: item.opacity as f32,
            ..Default::default()
        };
        band.draw_pixmap(
            x as i32,
            y as i32,
            layer.as_ref(),
            &paint,
            Transform::identity(),
            None,
        );
        Ok(())
    }

    fn background(&self) -> [u8; 4] {
        canvas_rgba(&self.doc.drawing().background).unwrap_or([255; 4])
    }
}

fn rgba([r, g, b, a]: [u8; 4]) -> String {
    match a {
        0 => "none".to_owned(),
        255 => format!("#{r:02x}{g:02x}{b:02x}"),
        _ => format!("rgba({r},{g},{b},{})", f64::from(a) / 255.),
    }
}

fn path_svg(points: &[[f64; 2]], fill: Option<&str>) -> String {
    let mut data = String::new();
    for [x, y] in points {
        data.push_str(&format!("{x},{y} "));
    }
    match fill {
        None => format!(r#"<polyline points="{data}" fill="none"/>"#),
        Some(color) => format!(r#"<polygon points="{data}" fill="{color}"/>"#),
    }
}

/// Render positioned text identically for normal labels and JSON Canvas
/// cards. Polygonal PNG glyphs and accessible SVG text share the same anchor.
#[expect(
    clippy::too_many_arguments,
    reason = "Text line rendering takes explicit output buffer, coordinates, typography, stroke, and fallback glyph outline parameters"
)]
fn text_line(
    xml: &mut String,
    line: &str,
    [tx, baseline]: [f64; 2],
    size: f64,
    family: CanvasTypeface,
    alignment: CanvasTextAlign,
    stroke: &str,
    outline: Option<&OnceCell<char>>,
) -> Result<()> {
    let local = OnceCell::new();
    if let Some(missing) = outline.or_else(|| (family != CanvasTypeface::Sans).then_some(&local)) {
        let (path, advance) = CanvasGlyphs::line_in(line, size as f32, family, missing)?;
        let tx = tx - advance * alignment.fraction();
        xml.push_str(&format!(r#"<path fill="{stroke}" stroke="none" transform="translate({tx} {baseline})" d="{path}"/>"#));
    } else {
        let anchor = match alignment {
            CanvasTextAlign::Start => "start",
            CanvasTextAlign::Center => "middle",
            CanvasTextAlign::End => "end",
        };
        let line: String = line
            .chars()
            .filter(|c| *c == '\t' || !c.is_control())
            .collect();
        let safe = line
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;");
        xml.push_str(&format!(r#"<text xml:space="preserve" text-anchor="{anchor}" stroke="none" fill="{stroke}" x="{tx}" y="{baseline}" font-family="sans-serif" font-size="{size}">{safe}</text>"#));
    }
    Ok(())
}

impl CanvasCard {
    fn vector(
        &self,
        xml: &mut String,
        bounds: CanvasRect,
        outline: Option<&OnceCell<char>>,
    ) -> Result<()> {
        let (x, y, w, h) = (bounds.x, bounds.y, bounds.width, bounds.height);
        let border = rgba(self.border);
        let fill = rgba(self.fill);
        let radius = Self::RADIUS.min(w.min(h) * 0.5);
        let top = -self.header();
        let height = h - top;
        // Nested viewports clip glyphs even when a viewer uses a wider font.
        xml.push_str(&format!(r#"<g transform="translate({x} {y})"><rect width="{w}" height="{h}" rx="{radius}" fill="{fill}" stroke="{border}"/><svg y="{top}" width="{w}" height="{height}" viewBox="0 {top} {w} {height}" overflow="hidden">"#));
        if let Some(badge) = self.badge {
            let accent = rgba(self.accent);
            xml.push_str(&format!(r#"<rect x="{}" y="{}" width="{}" height="{}" rx="8" stroke="none" fill="{accent}"/>"#, badge.x, badge.y, badge.width, badge.height));
        }
        for line in &self.lines {
            let anchor = if line.centered {
                CanvasTextAlign::Center
            } else {
                CanvasTextAlign::Start
            };
            let [x, y] = line.position;
            text_line(
                xml,
                &line.text,
                [x, y + line.size],
                line.size,
                CanvasTypeface::Sans,
                anchor,
                &rgba(line.color),
                outline,
            )?;
        }
        xml.push_str("</svg></g>");
        Ok(())
    }
}

fn dash_path(
    xml: &mut String,
    pattern: CanvasDashPattern,
    points: &[[f64; 2]],
) -> std::fmt::Result {
    let mut result = Ok(());
    let start = xml.len();
    pattern.runs(points, |run| {
        if xml.len() == start {
            xml.push_str(r#"<path fill="none" d=""#);
        }
        for (i, [x, y]) in run.iter().enumerate() {
            let op = if i == 0 { 'M' } else { 'L' };
            result = result.and_then(|()| write!(xml, "{op}{x} {y}"));
        }
    });
    if xml.len() != start {
        xml.push_str(r#""/>"#);
    }
    result
}

fn vector(
    item: &CanvasElement,
    band: Option<(CanvasRect, f64, &OnceCell<char>)>,
    background: &str,
) -> Result<String> {
    let outline = band.map(|(_, _, missing)| missing);
    let b = item.bounds;
    let [cx, cy] = b.center();
    let (x, y, w, h) = (b.x, b.y, b.width, b.height);
    let [x2, y2] = b.end();
    let stroke = rgba(canvas_rgba(&item.stroke).unwrap_or([31, 32, 39, 255]));
    let mut xml = format!(
        r#"<g transform="rotate({} {cx} {cy})" opacity="{}" stroke="{stroke}" stroke-width="{}" stroke-linecap="round" stroke-linejoin="round" fill="{}">"#,
        item.angle.to_degrees(),
        item.opacity,
        item.stroke_width(),
        rgba(canvas_rgba(&item.fill).unwrap_or([0; 4]))
    );
    if let Some(card) = &item.card {
        card.vector(&mut xml, b, outline)?;
        xml.push_str("</g>\n");
        return Ok(xml);
    }
    // Keep a vector dash array in SVG. For the rasterizer, bound the
    // number of dash segments by the visible strip, even on a long line.
    let pattern = band.and_then(|(view, scale, _)| CanvasDashPattern::visible(item, view, scale));
    let dash_array = item.dash_lengths().filter(|_| band.is_none());
    if let Some([dash, gap]) = dash_array {
        xml.push_str(&format!(r#"<g stroke-dasharray="{dash} {gap}">"#));
    } else if pattern.is_some() && item.kind.is_shape() {
        xml.push_str(r#"<g stroke="none">"#);
    }
    match item.kind {
        CanvasElementKind::Rectangle => {
            let radius = if item.rounded {
                (w.min(h) * 0.25).min(18.)
            } else {
                0.
            };
            xml.push_str(&format!(
                r#"<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{radius}"/>"#
            ));
        }
        CanvasElementKind::Ellipse => xml.push_str(&format!(
            r#"<ellipse cx="{cx}" cy="{cy}" rx="{}" ry="{}"/>"#,
            w / 2.,
            h / 2.
        )),
        CanvasElementKind::Diamond => xml.push_str(&format!(
            r#"<polygon points="{x},{cy} {cx},{y} {x2},{cy} {cx},{y2}"/>"#
        )),
        CanvasElementKind::Line | CanvasElementKind::Arrow | CanvasElementKind::Freedraw => {
            let path = item.path();
            let heads = item.arrowheads(&path);
            let mut encoded = Ok(());
            CanvasArrowheadShape::paint_shaft(&path, &heads, |piece| {
                if let Some(pattern) = pattern {
                    encoded = encoded.and_then(|()| dash_path(&mut xml, pattern, piece));
                } else {
                    xml.push_str(&path_svg(piece, None));
                }
            });
            encoded?;
            if dash_array.is_some() {
                xml.push_str("</g>");
            }
            for head in heads {
                let fill = match &head {
                    CanvasArrowheadShape::Stroke(_) => None,
                    CanvasArrowheadShape::Solid(_) => Some(stroke.as_str()),
                    CanvasArrowheadShape::Hollow(_) => Some(background),
                };
                xml.push_str(&path_svg(head.points(), fill));
            }
        }
        CanvasElementKind::Unknown => xml.push_str(&format!(
            r#"<rect x="{x}" y="{y}" width="{w}" height="{h}" stroke-dasharray="5 4"/>"#
        )),
        CanvasElementKind::Image | CanvasElementKind::Text => {}
    }
    if item.kind.is_shape() && (pattern.is_some() || dash_array.is_some()) {
        xml.push_str("</g>");
        if let Some(pattern) = pattern {
            dash_path(&mut xml, pattern, &item.stroke_outline())?;
        }
    }
    if let Some(text) = item.display_text() {
        let b = item
            .edge_caption
            .as_ref()
            .map_or(b, |caption| caption.bounds);
        let size = item.font_size;
        let alignment = item.text_align().unwrap_or(CanvasTextAlign::Start);
        if item.on_arrow() {
            let area = b.expand(4.);
            xml.push_str(&format!(r#"<rect x="{}" y="{}" width="{}" height="{}" rx="3" stroke="none" fill="{background}"/>"#, area.x, area.y, area.width, area.height));
        }
        let (tx, ty) = if item.edge_caption.is_some() {
            (b.x, b.y)
        } else if item.kind.is_path() {
            (cx, cy - size - 5.)
        } else if item.kind == CanvasElementKind::Rectangle {
            (x + 6., y + 4.)
        } else {
            (x, y)
        };
        let tx = tx + b.width * alignment.fraction();
        for (i, line) in text.lines().enumerate() {
            let baseline = ty + size * (1. + i as f64 * item.line_height);
            text_line(
                &mut xml,
                line,
                [tx, baseline],
                size,
                item.typeface,
                alignment,
                &stroke,
                outline,
            )?;
        }
    }
    xml.push_str("</g>\n");
    Ok(xml)
}

#[cfg(test)]
#[path = "canvas_render_tests.rs"]
mod tests;
