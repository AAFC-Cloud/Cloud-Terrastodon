use super::CanvasAssets;
use super::CanvasCard;
use super::CanvasDocument;
use super::CanvasElement;
use super::CanvasElementKind;
use super::CanvasExportOptions;
use super::CanvasImageMime;
use super::CanvasRaster;
use super::CanvasRect;
use super::CanvasTextAlign;
use super::EmbeddedScene;
use super::canvas_glyphs::CanvasGlyphs;
use super::canvas_rgba;
use base64::engine::general_purpose::STANDARD;
use base64::write::EncoderWriter;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use image::codecs::png::PngDecoder;
use resvg::tiny_skia::Color;
use resvg::tiny_skia::FilterQuality;
use resvg::tiny_skia::Pixmap;
use resvg::tiny_skia::PixmapPaint;
use resvg::tiny_skia::PixmapRef;
use resvg::tiny_skia::Transform;
use resvg::usvg::WriteOptions;
use std::io::Cursor;
use std::io::Write;
use teamy_cancellation::CancellationScope;

/// Static views always use the source assets. Each PNG band has a bounded
/// output buffer and visits only layers intersecting that portion of the view.
pub(super) struct CanvasRender<'a> {
    assets: &'a CanvasAssets,
    doc: &'a CanvasDocument,
    bounds: CanvasRect,
    size: [u32; 2],
    scale: f64,
    embed_scene: bool,
    scope: Option<&'a CancellationScope>,
}

impl<'a> CanvasRender<'a> {
    pub fn new(
        doc: &'a CanvasDocument,
        assets: &'a CanvasAssets,
        options: CanvasExportOptions,
        scope: Option<&'a CancellationScope>,
    ) -> Result<Self> {
        let frame = options.output_view(doc)?;
        Ok(Self {
            assets,
            doc,
            bounds: frame.bounds(),
            size: frame.size.map(|d| d.ceil() as u32),
            scale: frame.zoom,
            embed_scene: options.embed_scene,
            scope,
        })
    }

    pub fn svg(&self, mut out: impl Write) -> Result<()> {
        let [w, h] = self.size;
        let b = self.bounds;
        let background = color(&self.doc.drawing().background);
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
                    &self.doc.scene().portable_json(self.assets, self.scope)?
                )?
            )?;
        }
        writeln!(
            out,
            r#"<rect x="{}" y="{}" width="{}" height="{}" fill="{background}"/>"#,
            b.x, b.y, b.width, b.height
        )?;
        for item in &self.doc.drawing().elements {
            if let Some(scope) = self.scope {
                scope.bail_if_cancelled()?;
            }
            if !item.visible_bounds().intersects(b) {
                continue;
            }
            if item.kind == CanvasElementKind::Image {
                self.svg_image(item, &mut out)?;
            } else {
                out.write_all(vector(item, false, &background)?.as_bytes())?;
            }
        }
        writeln!(out, "</svg>")?;
        Ok(())
    }

    fn source(&self, item: &CanvasElement) -> Result<(Vec<u8>, bool)> {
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

    pub fn png(&self, out: impl Write) -> Result<()> {
        let [w, h] = self.size;
        // Downstream PNG filters and the compositor need complete scanlines.
        const BAND_BYTES: u32 = 64 * 1024 * 1024;
        ensure!(
            w <= BAND_BYTES / 4,
            "Output scanline exceeds 64 MiB. Reduce the export scale or use SVG."
        );
        let mut encoder = png::Encoder::new(out, w, h);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::Fast);
        encoder.set_filter(png::Filter::Sub);
        if self.embed_scene {
            let (keyword, text) = EmbeddedScene::png_metadata(
                &self.doc.scene().portable_json(self.assets, self.scope)?,
            )?;
            encoder.add_text_chunk(keyword, text)?;
        }
        let mut writer = encoder.write_header()?;
        let mut stream = writer.stream_writer_with_size(64 * 1024)?;
        let height = BAND_BYTES / (w * 4);
        let [r, g, b, a] = canvas_rgba(&self.doc.drawing().background).unwrap_or([255; 4]);
        let background = color(&self.doc.drawing().background);
        for top in (0..h).step_by(height as usize) {
            if let Some(scope) = self.scope {
                scope.bail_if_cancelled()?;
            }
            let rows = height.min(h - top);
            let mut band =
                Pixmap::new(w, rows).ok_or_else(|| eyre!("Could not allocate output band"))?;
            band.fill(Color::from_rgba8(r, g, b, a));
            let view = CanvasRect {
                x: self.bounds.x,
                y: self.bounds.y + f64::from(top) / self.scale,
                width: f64::from(w) / self.scale,
                height: f64::from(rows) / self.scale,
            };
            for item in &self.doc.drawing().elements {
                if let Some(scope) = self.scope {
                    scope.bail_if_cancelled()?;
                }
                if !item.visible_bounds().intersects(view) {
                    continue;
                }
                if item.kind == CanvasElementKind::Image {
                    self.png_image(&mut band, item, view)?;
                } else {
                    let xml = format!(
                        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{rows}" viewBox="{} {} {} {}" preserveAspectRatio="none">{}</svg>"#,
                        view.x,
                        view.y,
                        view.width,
                        view.height,
                        vector(item, true, &background)?
                    );
                    let tree = CanvasRaster::tree(xml.as_bytes())?;
                    resvg::render(&tree, Transform::identity(), &mut band.as_mut());
                }
            }
            CanvasRaster::unpremultiply(band.data_mut());
            stream.write_all(band.data())?;
        }
        stream.finish()?;
        writer.finish()?;
        Ok(())
    }

    fn png_image(&self, band: &mut Pixmap, item: &CanvasElement, view: CanvasRect) -> Result<()> {
        let (bytes, svg) = self.source(item)?;
        let b = item.bounds;
        let source = item.image_source_bounds();
        let raster = if svg {
            let side = (source.width.max(source.height) * self.scale)
                .ceil()
                .max(1.) as u32;
            ensure!(
                side <= 8192,
                "Vector source needs more than 256 MiB of raster workspace. Use SVG or a lower PNG scale."
            );
            CanvasRaster::svg(&bytes, side)?
        } else {
            CanvasRaster::decode(&bytes)?.0
        };
        let side = (b.width.max(b.height) * self.scale).ceil().max(1.) as u32;
        let pixels = raster.crop(item.uv).downsample(side);
        let [w, h] = pixels.size();
        let mut bytes = pixels.into_bytes();
        for px in bytes.as_chunks_mut::<4>().0 {
            let a = u32::from(px[3]);
            if a != 255 {
                for value in &mut px[..3] {
                    *value = ((u32::from(*value) * a + 127) / 255) as u8;
                }
            }
        }
        let image =
            PixmapRef::from_bytes(&bytes, w, h).ok_or_else(|| eyre!("Invalid source image"))?;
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
        band.draw_pixmap(0, 0, image, &paint, transform, None);
        Ok(())
    }
}

fn color(raw: &str) -> String {
    rgba(canvas_rgba(raw).unwrap_or([30, 30, 30, 255]))
}

fn rgba([r, g, b, a]: [u8; 4]) -> String {
    match a {
        0 => "none".to_owned(),
        255 => format!("#{r:02x}{g:02x}{b:02x}"),
        _ => format!("rgba({r},{g},{b},{})", f64::from(a) / 255.),
    }
}

fn polyline(points: &[[f64; 2]]) -> String {
    let mut data = String::new();
    for [x, y] in points {
        data.push_str(&format!("{x},{y} "));
    }
    format!(r#"<polyline points="{data}" fill="none"/>"#)
}

/// Render positioned text identically for normal labels and JSON Canvas
/// cards. Polygonal PNG glyphs and accessible SVG text share the same anchor.
fn text_line(
    xml: &mut String,
    line: &str,
    [tx, baseline]: [f64; 2],
    size: f64,
    alignment: CanvasTextAlign,
    stroke: &str,
    outline: bool,
) -> Result<()> {
    if outline {
        let (path, advance) = CanvasGlyphs::line(line, size as f32)?;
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
    fn vector(&self, xml: &mut String, bounds: CanvasRect, outline: bool) -> Result<()> {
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
                anchor,
                &rgba(line.color),
                outline,
            )?;
        }
        xml.push_str("</svg></g>");
        Ok(())
    }
}

fn vector(item: &CanvasElement, outline: bool, background: &str) -> Result<String> {
    let b = item.bounds;
    let [cx, cy] = b.center();
    let (x, y, w, h) = (b.x, b.y, b.width, b.height);
    let [x2, y2] = b.end();
    let stroke = color(&item.stroke);
    let mut xml = format!(
        r#"<g transform="rotate({} {cx} {cy})" opacity="{}" stroke="{stroke}" stroke-width="{}" stroke-linecap="round" stroke-linejoin="round" fill="{}">"#,
        item.angle.to_degrees(),
        item.opacity,
        item.weight,
        color(&item.fill)
    );
    if let Some(card) = &item.card {
        card.vector(&mut xml, b, outline)?;
        xml.push_str("</g>\n");
        return Ok(xml);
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
            xml.push_str(&polyline(&item.path()));
            for head in item.arrowheads() {
                xml.push_str(&polyline(&head));
            }
        }
        CanvasElementKind::Unknown => xml.push_str(&format!(
            r#"<rect x="{x}" y="{y}" width="{w}" height="{h}" stroke-dasharray="5 4"/>"#
        )),
        CanvasElementKind::Image | CanvasElementKind::Text => {}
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
mod tests {
    use super::*;
    use crate::CanvasAction;
    use crate::CanvasImage;
    use crate::CanvasScene;
    use crate::CanvasStore;
    use crate::CanvasViewport;
    use crate::interactive_scene_fields::SceneFields;
    use crate::interactive_scene_fields::set;
    use std::fs;
    use std::io::Cursor;

    #[test]
    fn flattened_views_and_embedded_exports_have_distinct_contents() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = CanvasStore::new(dir.path().join("library"));
        let base = store.create("Exports".into(), None, CanvasScene::blank()?)?;
        let doc = store.apply(
            &base,
            &[
                CanvasAction::Shape {
                    kind: CanvasElementKind::Rectangle,
                    bounds: CanvasRect::between([8., 8.], [120., 60.]),
                },
                CanvasAction::Style {
                    stroke: None,
                    fill: Some("#00ff44".into()),
                    rounded: None,
                    weight: None,
                },
                CanvasAction::Text {
                    at: [10., 66.],
                    text: "α <script> & hello".into(),
                },
                CanvasAction::Path {
                    kind: CanvasElementKind::Arrow,
                    points: vec![[150., 10.], [190., 99.], [310., 17.]],
                    curved: true,
                    bind: false,
                },
                CanvasAction::Text {
                    at: [900., 66.],
                    text: "Outside".into(),
                },
                CanvasAction::View {
                    viewport: CanvasViewport {
                        center: [160., 60.],
                        size: [320., 120.],
                        zoom: 1.,
                    },
                },
            ],
        )?;
        for ext in ["png", "svg"] {
            for embed in [false, true] {
                let dest = dir.path().join(format!("view-{embed}.{ext}"));
                let options = CanvasExportOptions {
                    embed_scene: embed,
                    current_view: true,
                    scale: Some(1.5),
                    ..Default::default()
                };
                store.export_with(&doc, &dest, options)?;
                let bytes = fs::read(&dest)?;
                let payload = if ext == "png" {
                    let (image, _) = CanvasRaster::decode(&bytes)?;
                    assert_eq!(image.size(), [480, 180]);
                    let pixel = 4 * (30 * 480 + 70);
                    assert_eq!(image.bytes()[pixel..pixel + 4], [0, 255, 68, 255]);
                    assert!(
                        image.bytes()[100 * 480 * 4..]
                            .as_chunks::<4>()
                            .0
                            .iter()
                            .any(|p| p[0] < 170)
                    );
                    EmbeddedScene::from_png(Cursor::new(&bytes))?
                } else {
                    let svg = std::str::from_utf8(&bytes)?;
                    assert!(svg.contains("α &lt;script&gt; &amp; hello"));
                    assert!(!svg.contains("<script>") && !svg.contains("Outside"));
                    CanvasRaster::tree(&bytes)?;
                    EmbeddedScene::from_svg(svg)?
                };
                assert_eq!(payload.is_some(), embed);
                if embed {
                    let copy = store.import(&dest)?;
                    assert!(copy.document.same_content(&doc.document));
                } else {
                    assert!(store.import(&dest).is_err());
                }
            }
        }
        Ok(())
    }

    #[test]
    fn cropped_mirrored_image_uses_original_pixels_and_preserves_the_source() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let store = CanvasStore::new(dir.path().join("library"));
        let base = store.create("Image test".into(), None, CanvasScene::blank()?)?;
        let mut pixels = vec![0; 40 * 10 * 4];
        for (n, px) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            px.copy_from_slice(&[if n % 40 < 20 { 250 } else { 0 }, 32, 76, 255]);
        }
        let source = CanvasRaster::from_rgba(40, 10, pixels)?;
        let stored = CanvasImage::paste(&store.assets(), &source)?;
        let mut scene = stored
            .place(&base.document, [0., 0.], Some(20.))?
            .scene()
            .clone();
        let fields = &mut scene.elements[0];
        set(fields, "scale", &[-1, 1])?;
        set(fields, "height", &10)?;
        set(fields, "y", &-5)?;
        let mut crop = SceneFields::new();
        for (key, value) in [
            ("naturalWidth", 40),
            ("naturalHeight", 10),
            ("x", 10),
            ("y", 0),
            ("width", 20),
            ("height", 10),
        ] {
            set(&mut crop, key, &value)?;
        }
        set(fields, "crop", &crop)?;
        let doc = CanvasDocument::open(scene)?.apply(&[CanvasAction::View {
            viewport: CanvasViewport {
                center: [0., 0.],
                size: [20., 10.],
                zoom: 1.,
            },
        }])?;
        let doc = store.commit(&base, doc, "Crop")?;
        let dest = dir.path().join("crop.png");
        store.export_with(
            &doc,
            &dest,
            CanvasExportOptions {
                embed_scene: true,
                current_view: true,
                ..Default::default()
            },
        )?;
        let (result, _) = CanvasRaster::decode(&fs::read(&dest)?)?;
        assert_eq!(result.size(), [20, 10]);
        assert_eq!(&result.bytes()[0..4], &[0, 32, 76, 255]);
        assert_eq!(&result.bytes()[76..80], &[250, 32, 76, 255]);
        let copy = store.import(&dest)?;
        assert!(copy.document.same_content(&doc.document));
        assert_eq!(store.assets().read(stored.digest())?, source.png()?);
        Ok(())
    }
}
