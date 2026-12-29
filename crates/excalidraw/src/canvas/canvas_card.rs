use super::CanvasCardKind;
use super::CanvasCardLine;
use super::CanvasElement;
use super::CanvasElementKind;
use super::CanvasRect;
use super::JsonCanvasNodeKind;
use super::canvas_rgba;
use super::canvas_text_layout::CanvasTextLayout;
use eyre::Result;
use facet::Facet;

/// Display-only layout for JSON Canvas nodes and CT addresses. The original Markdown, URL,
/// file path and extension data never come from these shortened lines.
#[derive(Clone, Debug, Facet, PartialEq)]
pub struct CanvasCard {
    pub kind: CanvasCardKind,
    pub border: [u8; 4],
    pub fill: [u8; 4],
    pub accent: [u8; 4],
    pub badge: Option<CanvasRect>,
    pub lines: Vec<CanvasCardLine>,
    pub abbreviated: bool,
}

impl CanvasCard {
    pub const RESOURCE_SIZE: [f64; 2] = [384., 86.];
    pub const RADIUS: f64 = 12.;
    pub const HEADING: f64 = 32.;

    pub fn header(&self) -> f64 {
        if self.kind == CanvasCardKind::Group && !self.lines.is_empty() {
            Self::HEADING
        } else {
            0.
        }
    }

    pub(super) fn layout(item: &CanvasElement, kind: CanvasCardKind) -> Result<Self> {
        let source = item
            .resource_address()
            .or(item.text.as_deref())
            .unwrap_or_default();
        let caption;
        let source = if let Some(card) = &item.reference.card_presentation {
            let title = if card.title.is_empty() {
                source
            } else {
                &card.title
            };
            caption = if card.subtitle.is_empty() {
                title.to_owned()
            } else {
                format!("{title}\n{}", card.subtitle)
            };
            caption.as_str()
        } else {
            source
        };
        let w = item.bounds.width;
        let h = item.bounds.height;
        let default = item.stroke == "#1e1e1e";
        let accent = if default {
            match kind {
                CanvasCardKind::Resource => [24, 100, 171, 255],
                CanvasCardKind::File => [54, 99, 171, 255],
                CanvasCardKind::Link => [16, 124, 116, 255],
                _ => [75, 90, 118, 255],
            }
        } else {
            canvas_rgba(&item.stroke).unwrap_or([75, 90, 118, 255])
        };
        let white = [255; 4];
        let ink = [29, 40, 65, 255];
        let fill = match canvas_rgba(&item.fill) {
            Some([_, _, _, 0]) | None => match kind {
                CanvasCardKind::Group => blend(white, accent, 8),
                CanvasCardKind::Text => white,
                _ => blend(white, accent, 5),
            },
            Some(rgba) => rgba,
        };
        let mut card = Self {
            kind,
            border: blend(white, accent, if default { 43 } else { 72 }),
            fill,
            accent: blend(white, accent, 15),
            badge: None,
            lines: Vec::new(),
            abbreviated: false,
        };
        let padding = 14_f64.min(w * 0.12).min(h * 0.18);
        let body = CanvasRect {
            x: padding,
            y: padding,
            width: w - 2. * padding,
            height: h - 2. * padding,
        };
        let tone = blend(ink, accent, 70);
        match kind {
            CanvasCardKind::Group => {
                if !source.is_empty() {
                    let heading = CanvasRect {
                        x: 0.,
                        y: -Self::HEADING,
                        width: w,
                        height: Self::HEADING,
                    };
                    card.wrap(source, heading, 21., 1.25, false, tone)?;
                }
            }
            CanvasCardKind::Text => {
                let display = preview_markdown(source);
                card.abbreviated = display != source;
                card.wrap(&display, body, item.font_size, item.line_height, false, ink)?;
            }
            CanvasCardKind::File | CanvasCardKind::Link | CanvasCardKind::Resource => {
                let label = if kind == CanvasCardKind::File {
                    "FILE"
                } else if kind == CanvasCardKind::Link {
                    "LINK"
                } else {
                    "CT"
                };
                let (badge, content, centered, font) = if h >= 134. && w >= 120. {
                    let y = (h * 0.5 - 50.).max(padding);
                    let badge = CanvasRect {
                        x: (w - 78.) * 0.5,
                        y,
                        width: 78.,
                        height: 34.,
                    };
                    let top = y + 46.;
                    (
                        Some(badge),
                        CanvasRect {
                            y: top,
                            height: h - top - padding,
                            ..body
                        },
                        true,
                        24.,
                    )
                } else if w >= 180. && h >= 46. {
                    let badge = CanvasRect {
                        x: padding,
                        y: h * 0.5 - 15.,
                        width: 54.,
                        height: 30.,
                    };
                    (
                        Some(badge),
                        CanvasRect {
                            x: padding + 65.,
                            width: body.width - 65.,
                            ..body
                        },
                        false,
                        if kind == CanvasCardKind::Resource {
                            16.
                        } else {
                            17.
                        },
                    )
                } else {
                    (None, body, false, 16.)
                };
                if let Some(area) = badge {
                    card.badge = Some(area);
                    let size = if centered { 16. } else { 14. };
                    card.lines.push(CanvasCardLine {
                        text: label.into(),
                        position: [area.center()[0], area.center()[1] - size * 0.625],
                        size,
                        centered: true,
                        color: tone,
                    });
                }
                card.wrap(source, content, font, 1.25, centered, ink)?;
                if !centered
                    && badge.is_some()
                    && let [_, titles @ ..] = &mut card.lines[..]
                    && let (Some(first), Some(last)) = (titles.first(), titles.last())
                {
                    let center = (first.position[1] + last.position[1] + font * 1.25) * 0.5;
                    for line in titles {
                        line.position[1] += h * 0.5 - center;
                    }
                }
            }
        }
        Ok(card)
    }

    fn wrap(
        &mut self,
        source: &str,
        area: CanvasRect,
        font: f64,
        line_height: f64,
        centered: bool,
        color: [u8; 4],
    ) -> Result<()> {
        let row = font * line_height;
        let rows = (area.height / row).floor().max(0.) as usize;
        if rows == 0 || area.width <= 0. {
            self.abbreviated |= !source.is_empty();
            return Ok(());
        }
        let layout = CanvasTextLayout::measure(source, font, line_height, area.width)?;
        let more = layout.height > area.height + 1e-6;
        self.abbreviated |= more || layout.width > area.width + 1e-6;
        let x = if centered { area.center()[0] } else { area.x };
        for (i, line) in layout.text.split('\n').take(rows).enumerate() {
            let value = if more && i + 1 == rows {
                CanvasTextLayout::abbreviated(line, font, area.width)?
            } else {
                line.to_owned()
            };
            if !value.is_empty() {
                self.lines.push(CanvasCardLine {
                    text: value,
                    position: [x, area.y + i as f64 * row],
                    size: font,
                    centered,
                    color,
                });
            }
        }
        Ok(())
    }
}

fn blend(base: [u8; 4], color: [u8; 4], percent: u16) -> [u8; 4] {
    std::array::from_fn(|i| {
        ((u16::from(base[i]) * (100 - percent) + u16::from(color[i]) * percent) / 100) as u8
    })
}

/// Render a standalone Markdown list link as its label. This is a local
/// preview only. No Markdown, HTML, image or link target is executed.
fn preview_markdown(source: &str) -> String {
    source
        .split('\n')
        .map(|line| {
            let line = line.strip_suffix('\r').unwrap_or(line);
            let Some(rest) = line
                .strip_prefix("- [")
                .or_else(|| line.strip_prefix("* ["))
            else {
                return line.to_owned();
            };
            let Some((title, destination)) = rest.split_once("](") else {
                return line.to_owned();
            };
            if title.is_empty()
                || !destination.ends_with(')')
                || destination[..destination.len() - 1].contains(')')
            {
                return line.to_owned();
            }
            format!("•  {title}")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

impl CanvasElement {
    /// Keep drag previews in sync without parsing the source scene.
    pub fn layout_preview(&mut self, old: &Self) -> Result<()> {
        if self.json_edge && self.points != old.points {
            if self.bounds.width == old.bounds.width && self.edge_caption.is_some() {
                let [x, y] = super::canvas_label::arrow_anchor(self, Some(0.5));
                if let Some(caption) = &mut self.edge_caption {
                    caption.bounds.x = x - caption.bounds.width * 0.5;
                    caption.bounds.y = y - caption.bounds.height * 0.5;
                }
            } else {
                self.layout_edge_caption()?;
            }
        }
        if self.bounds.width != old.bounds.width || self.bounds.height != old.bounds.height {
            self.layout_card()?;
        }
        Ok(())
    }

    pub fn has_json_caption(&self) -> bool {
        self.json_edge || self.json_node == Some(JsonCanvasNodeKind::Group)
    }

    pub fn can_edit_text(&self) -> bool {
        self.has_json_caption()
            || self.kind == CanvasElementKind::Text
                && self.reference.as_deref().is_none()
                && self
                    .json_node
                    .is_none_or(|kind| kind == JsonCanvasNodeKind::Text)
    }
}

cloud_terrastodon_registry::register_thing!(CanvasCard);
