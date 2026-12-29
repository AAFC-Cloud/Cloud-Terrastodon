use super::canvas_gesture::CanvasGesture;
use super::canvas_image_batch::CanvasImageBatch;
use super::canvas_image_issue::CanvasImageIssue;
use super::canvas_stroke::stroke_path;
use super::canvas_textures::CanvasTextures;
use super::canvas_visible_images::CanvasVisibleImages;
use crate::icons::portal_target_icon_in;
use cloud_terrastodon_excalidraw::CanvasArrowheadShape;
use cloud_terrastodon_excalidraw::CanvasCard;
use cloud_terrastodon_excalidraw::CanvasDashPattern;
use cloud_terrastodon_excalidraw::CanvasDocument;
use cloud_terrastodon_excalidraw::CanvasElement;
use cloud_terrastodon_excalidraw::CanvasElementKind;
use cloud_terrastodon_excalidraw::CanvasFallbackFont;
use cloud_terrastodon_excalidraw::CanvasRect;
use cloud_terrastodon_excalidraw::CanvasTypeface;
use cloud_terrastodon_excalidraw::CanvasViewport;
use cloud_terrastodon_excalidraw::ExcalidrawElementId;
use cloud_terrastodon_excalidraw::ExcalidrawStrokeStyle;
use cloud_terrastodon_excalidraw::canvas_rgba;
use cloud_terrastodon_ui_shell::portal_typography::CANVAS_FALLBACK_FACE;
use cloud_terrastodon_ui_shell::portal_typography::canvas_font_family;
use eframe::egui::Align2;
use eframe::egui::Color32;
use eframe::egui::Context;
use eframe::egui::FontData;
use eframe::egui::FontFamily;
use eframe::egui::FontId;
use eframe::egui::Id;
use eframe::egui::Image;
use eframe::egui::Painter;
use eframe::egui::Pos2;
use eframe::egui::Rect;
use eframe::egui::Shape;
use eframe::egui::Stroke;
use eframe::egui::StrokeKind;
use eframe::egui::TextStyle;
use eframe::egui::Ui;
use eframe::egui::Vec2;
use eframe::egui::ViewportId;
use eframe::egui::emath::Rot2;
use eframe::egui::epaint::TextShape;
use eframe::egui::epaint::text::FontInsert;
use eframe::egui::epaint::text::FontPriority;
use eframe::egui::epaint::text::InsertFontFamily;
use eframe::egui::load::TexturePoll;
use eframe::egui::vec2;
use std::cell::Cell;
use std::cell::OnceCell;

pub(super) const ACCENT: Color32 = Color32::from_rgb(88, 78, 210);
pub(super) const INK: Color32 = Color32::from_rgb(31, 32, 39);

pub(super) struct CanvasPainter {
    pub id: Id,
    pub paint: Painter,
    pub area: Rect,
    pub view: CanvasViewport,
    pub editing_text: Option<ExcalidrawElementId>,
    document_family: OnceCell<FontFamily>,
    fallback_checked: Cell<bool>,
}

impl CanvasPainter {
    pub fn new(id: Id, painter: &Painter, area: Rect, view: CanvasViewport) -> Self {
        Self {
            id,
            paint: painter.with_clip_rect(area),
            editing_text: None,
            document_family: OnceCell::new(),
            fallback_checked: Cell::new(false),
            area,
            view,
        }
    }

    // One font-definition lookup per drawing surface, independent of the
    // number of text lines. The host can replace its fonts between passes.
    fn family(ctx: &Context) -> (FontFamily, bool) {
        ctx.fonts(|fonts| {
            let definitions = fonts.definitions();
            let name = canvas_font_family();
            let family = if definitions.families.contains_key(&name) {
                name
            } else {
                FontFamily::Proportional
            };
            // The portal relinks retained faces when it synchronizes
            // families. Here only a genuinely new face needs add_font.
            let checked = definitions.font_data.contains_key(CANVAS_FALLBACK_FACE)
                || (CanvasFallbackFont::checked() && CanvasFallbackFont::cached().is_none());
            (family, checked)
        })
    }

    fn document_font(&self, size: f32, text: &str) -> FontId {
        let ctx = self.paint.ctx();
        let family = self.document_family.get_or_init(|| {
            let (family, checked) = Self::family(ctx);
            self.fallback_checked.set(checked);
            family
        });
        if !self.fallback_checked.get() && CanvasFallbackFont::needed(text) {
            self.fallback_checked.set(true);
            Self::include_fallback(ctx, family);
        }
        FontId::new(size.clamp(2., 256.), family.clone())
    }

    pub(super) fn element_font(&self, size: f32, text: &str, face: CanvasTypeface) -> FontId {
        let mut font = self.document_font(size, text);
        match face {
            CanvasTypeface::Sans => {}
            CanvasTypeface::Mono => font.family = FontFamily::Monospace,
            CanvasTypeface::Sketch | CanvasTypeface::Excalifont => {
                let (name, bytes) = if face == CanvasTypeface::Excalifont {
                    ("Excalifont", CanvasTypeface::EXCALIFONT_BYTES)
                } else {
                    ("Terrastodon Sketch", CanvasTypeface::SKETCH_BYTES)
                };
                let ctx = self.paint.ctx();
                let family = FontFamily::Name(name.into());
                let installed = ctx.fonts(|f| f.definitions().families.contains_key(&family));
                if installed {
                    font.family = family;
                } else {
                    let id = Id::new(("install-canvas-font", name));
                    let pass = ctx.cumulative_pass_nr();
                    if ctx.data_mut(|d| {
                        let new = d.get_temp::<u64>(id) != Some(pass);
                        d.insert_temp(id, pass);
                        new
                    }) {
                        ctx.add_font(FontInsert::new(
                            name,
                            FontData::from_static(bytes),
                            vec![InsertFontFamily {
                                family,
                                priority: FontPriority::Highest,
                            }],
                        ));
                        ctx.request_repaint();
                    }
                }
            }
        }
        font
    }

    pub(super) fn editing_font(ui: &Ui, text: &str) -> FontId {
        let (family, checked) = Self::family(ui.ctx());
        if !checked && CanvasFallbackFont::needed(text) {
            Self::include_fallback(ui.ctx(), &family);
        }
        FontId::new(TextStyle::Body.resolve(ui.style()).size, family)
    }

    fn include_fallback(ctx: &Context, family: &FontFamily) {
        let id = Id::new(CANVAS_FALLBACK_FACE);
        if !CanvasFallbackFont::checked() {
            // The first label can require a large system collection. Never
            // read that file or wait on another thread in an egui pass.
            let start = ctx.data_mut(|data| {
                if data.get_temp::<bool>(id).is_some() {
                    return false;
                }
                data.insert_temp(id, true);
                true
            });
            if start {
                let ctx = ctx.clone();
                tokio::task::spawn_blocking(move || {
                    if CanvasFallbackFont::load().is_some() {
                        // The portal drives all panes from ROOT, including
                        // secondary windows. The active viewport can change
                        // before this worker finishes.
                        ctx.request_repaint_of(ViewportId::ROOT);
                    }
                });
            }
            return;
        }
        let Some(font) = CanvasFallbackFont::cached() else {
            return;
        };
        // add_font only becomes visible on the following pass. More than
        // one visible line or split pane can request the same face now.
        let pass = ctx.cumulative_pass_nr_for(ViewportId::ROOT);
        let pending = ctx.data_mut(|data| {
            let pending = data.get_temp::<u64>(id) == Some(pass);
            data.insert_temp(id, pass);
            pending
        });
        if pending {
            return;
        }
        ctx.add_font(FontInsert::new(
            CANVAS_FALLBACK_FACE,
            FontData::from_static(font.data()),
            vec![InsertFontFamily {
                family: family.clone(),
                priority: FontPriority::Lowest,
            }],
        ));
        ctx.request_repaint_of(ViewportId::ROOT);
    }

    /// Letterbox a world frame so its crop and aspect ratio match the source.
    /// Overview, export and history all share the normal drawing and image cache.
    pub fn preview(
        id: Id,
        painter: &Painter,
        frame: Rect,
        viewport: CanvasViewport,
        doc: &CanvasDocument,
        textures: &mut CanvasTextures,
        selection: Option<&[ExcalidrawElementId]>,
    ) {
        if !frame.is_positive() || !painter.clip_rect().intersects(frame) {
            return;
        }
        let view = viewport.preview([f64::from(frame.width()), f64::from(frame.height())]);
        let area = Rect::from_center_size(
            frame.center(),
            vec2(view.size[0] as f32, view.size[1] as f32),
        );
        Self::new(id, painter, area, view).paint_layers(doc, textures, None, selection);
        painter.rect_stroke(
            area,
            3,
            Stroke::new(1., Color32::from_black_alpha(42)),
            StrokeKind::Outside,
        );
    }

    pub fn pos(&self, world: [f64; 2]) -> Pos2 {
        let [x, y] = self.view.screen(world);
        self.area.min + vec2(x as f32, y as f32)
    }

    pub fn local(&self, p: Pos2) -> [f64; 2] {
        let d = p - self.area.min;
        [d.x as f64, d.y as f64]
    }

    pub fn world(&self, p: Pos2) -> [f64; 2] {
        self.view.world(self.local(p))
    }

    pub fn rect(&self, b: CanvasRect) -> Rect {
        Rect::from_min_max(self.pos([b.x, b.y]), self.pos(b.end()))
    }

    /// Use screen-space spacing so zooming in reveals short spans.
    pub fn midpoints<'a>(
        &'a self,
        item: &'a CanvasElement,
    ) -> impl Iterator<Item = (usize, Pos2)> + 'a {
        let visible = self.area.expand(7.);
        item.bend_handles(40. / self.view.zoom)
            .filter_map(move |(index, at)| {
                let p = self.pos(at);
                visible.contains(p).then_some((index, p))
            })
    }

    /// Pick and draw exactly the same visible vertices. At low zoom, leave
    /// room between handles on dense paths while keeping both endpoints.
    pub fn vertices<'a>(
        &'a self,
        item: &'a CanvasElement,
    ) -> impl Iterator<Item = (usize, Pos2)> + 'a {
        let visible = self.area.expand(7.);
        let mut previous = None::<Pos2>;
        let last = item.points.last().map(|&p| self.pos(p));
        let spacing = if item.kind == CanvasElementKind::Freedraw {
            24.
        } else {
            12.
        };
        item.points
            .iter()
            .enumerate()
            .filter_map(move |(index, &point)| {
                let p = self.pos(point);
                if !visible.contains(p) {
                    return None;
                }
                if index != 0
                    && index + 1 != item.points.len()
                    && (previous.is_some_and(|prev| prev.distance(p) < spacing)
                        || last.is_some_and(|end| end.distance(p) < spacing))
                {
                    return None;
                }
                previous = Some(p);
                Some((index, p))
            })
    }

    pub fn scene(
        &self,
        doc: &CanvasDocument,
        textures: &mut CanvasTextures,
        gesture: Option<&CanvasGesture>,
    ) -> CanvasVisibleImages {
        self.paint_layers(doc, textures, gesture, None)
    }

    fn paint_layers(
        &self,
        doc: &CanvasDocument,
        textures: &mut CanvasTextures,
        gesture: Option<&CanvasGesture>,
        selection: Option<&[ExcalidrawElementId]>,
    ) -> CanvasVisibleImages {
        let mut images = CanvasVisibleImages::default();
        let drawing = doc.drawing();
        let bounds = self.view.bounds();
        self.paint
            .rect_filled(self.area, 0, ink(&drawing.background, 1., Color32::WHITE));
        let delay = textures.observe(self);
        let scale = self.view.zoom * f64::from(self.paint.ctx().pixels_per_point());
        let max_side = self.paint.ctx().input(|i| i.max_texture_side);
        let mut batch = CanvasImageBatch::new(&self.paint);
        for item in drawing.elements_for(selection) {
            let preview = gesture.and_then(|g| g.preview(doc, item));
            let item = preview.as_ref().unwrap_or(item);
            if !item.visible_bounds().intersects(bounds) {
                continue;
            }
            let rect = self.rect(item.bounds);
            if item.kind == CanvasElementKind::Image {
                if !rect.is_positive() {
                    continue;
                }
                let asset = item.file_id.as_deref().and_then(|id| doc.scene().asset(id));
                let key = asset.and_then(|a| a.digest());
                let error = key.is_none_or(|key| textures.error(key).is_some());
                if error {
                    images.issues.push(CanvasImageIssue {
                        element: item.id.clone(),
                        digest: key.copied(),
                    });
                }
                let source = item.image_source_bounds();
                let pixels = [source.width * scale, source.height * scale];
                if let Some(level) = asset.and_then(|a| textures.sample(a, pixels, max_side, delay))
                {
                    images.shown += 1;
                    level.paint_into(&mut batch, rect, item.uv, item.angle, item.opacity);
                } else {
                    images.waiting += usize::from(!error);
                    let alpha = (item.opacity * 255.) as u8;
                    let color = if error {
                        Color32::from_rgba_unmultiplied(255, 233, 230, alpha)
                    } else {
                        Color32::from_rgba_unmultiplied(236, 238, 245, alpha)
                    };
                    let angle = item.angle as f32;
                    batch.placeholder(rect, angle, color);
                    if rect.width() > 120. && rect.height() > 32. {
                        batch.flush();
                        let message = if error {
                            "Image unavailable"
                        } else {
                            "Loading image…"
                        };
                        let ink = Color32::from_rgba_unmultiplied(104, 104, 104, alpha);
                        let galley = self.paint.layout_no_wrap(
                            message.to_owned(),
                            FontId::proportional(12.),
                            ink,
                        );
                        let origin = rect.center() - galley.size() * 0.5;
                        self.paint.add(Shape::Text(
                            TextShape::new(origin, galley, ink)
                                .with_angle_and_anchor(angle, Align2::CENTER_CENTER),
                        ));
                    }
                }
                continue;
            }
            batch.flush();
            let stroke = Stroke::new(
                (item.stroke_width() * self.view.zoom).clamp(0.45, 2048.) as f32,
                ink(&item.stroke, item.opacity, INK),
            );
            let fill = ink(&item.fill, item.opacity, Color32::TRANSPARENT);
            if let Some(card) = &item.card {
                self.card(item, card, rect, stroke.width);
                continue;
            }
            let pattern = CanvasDashPattern::visible(item, bounds, scale);
            if item.kind.is_path() {
                let path = item.path();
                let heads = item.arrowheads(&path);
                let paper = ink(&drawing.background, item.opacity, Color32::WHITE);
                if let Some(pattern) = pattern {
                    CanvasArrowheadShape::paint_shaft(&path, &heads, |piece| {
                        self.dashes(item, piece, pattern, stroke);
                    });
                } else if paper.a() == 255 {
                    self.line(item, &path, stroke);
                } else {
                    CanvasArrowheadShape::paint_shaft(&path, &heads, |piece| {
                        self.line(item, piece, stroke);
                    });
                }
                for head in heads {
                    paint_arrowhead(
                        &self.paint,
                        &head,
                        |p| self.pos(item.rotate(p, false)),
                        stroke,
                        paper,
                    );
                }
            } else if let Some(pattern) = pattern {
                let outline = item.stroke_outline();
                if fill != Color32::TRANSPARENT && outline.len() > 3 {
                    let points = outline
                        .iter()
                        .skip(1)
                        .map(|&p| self.pos(item.rotate(p, false)))
                        .collect();
                    self.paint
                        .add(Shape::convex_polygon(points, fill, Stroke::NONE));
                }
                self.dashes(item, &outline, pattern, stroke);
            } else if item.kind != CanvasElementKind::Text {
                self.shape(
                    item.kind,
                    rect,
                    item.angle as f32,
                    item.rounded,
                    fill,
                    stroke,
                );
            }
            if self.editing_text.as_ref() != Some(&item.id)
                && let Some(text) = item.display_text()
                && !text.is_empty()
            {
                let size = (item.font_size * self.view.zoom) as f32;
                let rect = item
                    .edge_caption
                    .as_ref()
                    .map_or(rect, |caption| self.rect(caption.bounds));
                if item.on_arrow() {
                    self.paint.rect_filled(
                        rect.expand(4. * self.view.zoom as f32),
                        0,
                        ink(&drawing.background, item.opacity, Color32::WHITE),
                    );
                }
                // At small scales use the glyph run's silhouette, rather than
                // saturating the UI font atlas with sub-pixel glyphs.
                if size < 2. {
                    self.paint.line_segment(
                        [rect.left_center(), rect.right_center()],
                        Stroke::new(0.65, stroke.color.gamma_multiply(0.45)),
                    );
                    continue;
                }
                let angle = item.angle as f32;
                let font = self.element_font(size, text, item.typeface);
                if let Some(align) = item.text_align() {
                    let row = size * item.line_height as f32;
                    let rotate = Rot2::from_angle(angle);
                    for (index, line) in text.split('\n').enumerate() {
                        if line.is_empty() {
                            continue;
                        }
                        let galley =
                            self.paint
                                .layout_no_wrap(line.to_owned(), font.clone(), stroke.color);
                        let anchor = rect.min
                            + vec2(
                                (rect.width() - galley.size().x) * align.fraction() as f32,
                                row * index as f32 + (row - galley.size().y) * 0.5,
                            );
                        let pos = rect.center() + rotate * (anchor - rect.center());
                        self.paint.add(Shape::Text(
                            TextShape::new(pos, galley, stroke.color).with_angle(angle),
                        ));
                    }
                    continue;
                }
                let anchor = if item.kind.is_path() {
                    rect.center() - vec2(0., size + 5.)
                } else if item.kind == CanvasElementKind::Rectangle {
                    rect.min + vec2(6., 4.) * self.view.zoom as f32
                } else {
                    rect.min
                };
                let pos = rect.center() + Rot2::from_angle(angle) * (anchor - rect.center());
                let galley = self
                    .paint
                    .layout_no_wrap(text.to_owned(), font, stroke.color);
                self.paint.add(Shape::Text(
                    TextShape::new(pos, galley, stroke.color).with_angle(angle),
                ));
                if item.reference.as_deref().is_some() {
                    self.paint.line_segment(
                        [rect.left_bottom(), rect.right_bottom()],
                        Stroke::new(1., ACCENT.gamma_multiply(0.65)),
                    );
                }
            }
        }
        batch.flush();
        images
    }

    fn card(&self, item: &CanvasElement, card: &CanvasCard, rect: Rect, weight: f32) {
        let zoom = self.view.zoom as f32;
        let color = |[r, g, b, a]: [u8; 4]| {
            Color32::from_rgba_unmultiplied(r, g, b, (f64::from(a) * item.opacity).round() as u8)
        };
        let radius = (CanvasCard::RADIUS as f32 * zoom).min(rect.width().min(rect.height()) * 0.5);
        self.paint.rect(
            rect,
            radius,
            color(card.fill),
            Stroke::new(weight, color(card.border)),
            StrokeKind::Middle,
        );
        let mut clip = rect;
        clip.min.y -= card.header() as f32 * zoom;
        let paint = self.paint.with_clip_rect(clip);
        let style = item.reference.card_presentation.as_ref();
        if let Some(address) = item.resource_address()
            && let target = super::canvas_resource_link::target(address)
            && (target.is_some() || style.is_some())
        {
            let side = (32. * zoom)
                .min(rect.height() * 0.65)
                .min(rect.width() * 0.24);
            let icon_rect = Rect::from_center_size(
                Pos2::new(rect.left() + side, rect.center().y),
                Vec2::splat(side),
            );
            let icon = style
                .and_then(|s| s.icon)
                .and_then(|key| crate::icons::canvas_icon_image(key).ok())
                .or_else(|| {
                    target
                        .as_ref()
                        .map(|t| Image::new(portal_target_icon_in(None, t)))
                });
            if let Some(icon) = icon
                && let Ok(TexturePoll::Ready { texture }) =
                    icon.load_for_size(paint.ctx(), icon_rect.size())
            {
                paint.image(
                    texture.id,
                    icon_rect,
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1., 1.)),
                    color([255; 4]),
                );
            }
            let at = Pos2::new(icon_rect.right() + 12. * zoom, rect.center().y);
            let width = (rect.right() - at.x - 10. * zoom).max(1.);
            let size = (17. * zoom).clamp(2., 256.);
            let title = style
                .map(|s| s.title.as_str())
                .filter(|s| !s.is_empty())
                .map(std::borrow::Cow::Borrowed)
                .or_else(|| target.as_ref().map(|t| t.title()))
                .unwrap_or_else(|| address.into());
            let text = paint.layout(
                title.to_string(),
                self.document_font(size, &title),
                color([29, 40, 65, 255]),
                width,
            );
            let subtitle = style.filter(|s| !s.subtitle.is_empty()).map(|s| {
                paint.layout(
                    s.subtitle.clone(),
                    self.document_font((13. * zoom).clamp(2., 256.), &s.subtitle),
                    color([77, 93, 116, 255]),
                    width,
                )
            });
            let extra = subtitle.as_ref().map_or(0., |s| s.size().y + 4. * zoom);
            let top = at - vec2(0., (text.size().y + extra) * 0.5);
            if let Some(subtitle) = subtitle {
                paint.galley(
                    top + vec2(0., text.size().y + 4. * zoom),
                    subtitle,
                    Color32::WHITE,
                );
            }
            paint.galley(top, text, Color32::WHITE);
            return;
        }
        if let Some(badge) = card.badge {
            paint.rect_filled(
                self.rect(badge.translated([item.bounds.x, item.bounds.y])),
                8. * zoom,
                color(card.accent),
            );
        }
        for line in &card.lines {
            let size = line.size as f32 * zoom;
            if size < 2. {
                continue;
            }
            let [x, y] = line.position;
            let at = self.pos([item.bounds.x + x, item.bounds.y + y + line.size * 0.625]);
            let align = if line.centered {
                Align2::CENTER_CENTER
            } else {
                Align2::LEFT_CENTER
            };
            paint.text(
                at,
                align,
                &line.text,
                self.document_font(size, &line.text),
                color(line.color),
            );
        }
    }

    fn dashes(
        &self,
        item: &CanvasElement,
        path: &[[f64; 2]],
        pattern: CanvasDashPattern,
        stroke: Stroke,
    ) {
        let mut segments = Vec::new();
        let radius = stroke.width * 0.5;
        let screen = |&p: &[f64; 2]| self.pos(item.rotate(p, false));
        let dotted = item.stroke_style == Some(ExcalidrawStrokeStyle::Dotted);
        let segment = |from: Pos2, to: Pos2| {
            if from == to {
                return Shape::circle_filled(from, radius, stroke.color);
            }
            let cap = (to - from).normalized() * radius;
            Shape::line_segment([from - cap, to + cap], stroke)
        };
        pattern.runs(path, |run| match run {
            // One dot can cross several sampled vertices on a curve.
            // Drawing their polyline instead would give it square caps.
            [a, .., b] if dotted => segments.push(Shape::circle_filled(
                screen(a).lerp(screen(b), 0.5),
                radius,
                stroke.color,
            )),
            [a, b] => segments.push(segment(screen(a), screen(b))),
            [_, _, _, ..] => {
                stroke_path(run.iter().map(screen).collect(), stroke, radius, |shape| {
                    segments.push(shape)
                });
            }
            _ => {}
        });
        self.paint.extend(segments);
    }

    fn line(&self, item: &CanvasElement, path: &[[f64; 2]], stroke: Stroke) {
        if path.len() < 2 {
            return;
        }
        let points = path
            .iter()
            .map(|&p| self.pos(item.rotate(p, false)))
            .collect();
        stroke_path(points, stroke, 0., |shape| {
            self.paint.add(shape);
        });
    }

    pub fn shape(
        &self,
        kind: CanvasElementKind,
        rect: Rect,
        angle: f32,
        rounded: bool,
        fill: Color32,
        stroke: Stroke,
    ) {
        let mid = rect.center();
        let rot = Rot2::from_angle(angle);
        let points = match kind {
            CanvasElementKind::Ellipse => {
                let count = ((rect.width().max(rect.height()) * 0.7) as usize).clamp(20, 128);
                (0..count)
                    .map(|i| {
                        mid + rot
                            * (Vec2::angled(std::f32::consts::TAU * i as f32 / count as f32)
                                * rect.size()
                                * 0.5)
                    })
                    .collect()
            }
            CanvasElementKind::Diamond => [
                rect.center_top(),
                rect.right_center(),
                rect.center_bottom(),
                rect.left_center(),
            ]
            .into_iter()
            .map(|p| mid + rot * (p - mid))
            .collect(),
            CanvasElementKind::Unknown => {
                self.paint
                    .rect_stroke(rect, 3, Stroke::new(1., Color32::GRAY), StrokeKind::Inside);
                if rect.width() > 92. && rect.height() > 28. {
                    self.paint.text(
                        mid,
                        Align2::CENTER_CENTER,
                        "Unsupported",
                        FontId::proportional(11.),
                        Color32::GRAY,
                    );
                }
                return;
            }
            _ if angle == 0. => {
                let radius = if rounded {
                    (rect.height().min(rect.width()) * 0.25).min(18. * self.view.zoom as f32)
                } else {
                    0.
                };
                self.paint
                    .rect(rect, radius, fill, stroke, StrokeKind::Middle);
                return;
            }
            _ => [
                rect.left_top(),
                rect.right_top(),
                rect.right_bottom(),
                rect.left_bottom(),
            ]
            .into_iter()
            .map(|p| mid + rot * (p - mid))
            .collect(),
        };
        self.paint.add(Shape::convex_polygon(points, fill, stroke));
    }
}

pub(super) fn paint_arrowhead(
    painter: &Painter,
    head: &CanvasArrowheadShape,
    screen: impl Fn([f64; 2]) -> Pos2,
    stroke: Stroke,
    paper: Color32,
) {
    let points = head.points().iter().copied().map(screen).collect();
    painter.add(match head {
        CanvasArrowheadShape::Stroke(_) => Shape::line(points, stroke),
        CanvasArrowheadShape::Solid(_) => Shape::convex_polygon(points, stroke.color, stroke),
        CanvasArrowheadShape::Hollow(_) => Shape::convex_polygon(points, paper, stroke),
    });
}

pub(super) fn zoom_label(scale: f64) -> String {
    let percent = 100. * scale;
    if percent < 0.1 {
        "<0.1%".into()
    } else if percent < 10. {
        format!("{percent:.1}%")
    } else if percent >= 1_000_000. {
        format!("{scale:.2e}×")
    } else {
        format!("{percent:.0}%")
    }
}

pub(super) fn ink(raw: &str, opacity: f64, fallback: Color32) -> Color32 {
    if let Some([r, g, b, a]) = canvas_rgba(raw) {
        Color32::from_rgba_unmultiplied(r, g, b, (f64::from(a) * opacity).round() as u8)
    } else {
        fallback
    }
}
