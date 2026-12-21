use eframe::egui::Color32;
use eframe::egui::FontId;
use eframe::egui::Label;
use eframe::egui::ScrollArea;
use eframe::egui::TextFormat;
use eframe::egui::TextStyle;
use eframe::egui::TextWrapMode;
use eframe::egui::Ui;
use eframe::egui::scroll_area::ScrollAreaOutput;
use eframe::egui::text::LayoutJob;
use std::ops::Range;
use std::sync::Mutex;
use vte::Params;
use vte::Parser;
use vte::Perform;

/// Plain copyable output plus the foreground changes from the command renderer.
/// Only the visible lines are shaped into galleys for a large result.
#[derive(Default)]
pub(crate) struct RenderedCellText {
    text: String,
    colors: Vec<(usize, Option<Color32>)>,
    line_ranges: Vec<Range<usize>>,
    measured_width: Mutex<Option<(FontId, f32, f32)>>,
}

impl Perform for RenderedCellText {
    fn print(&mut self, c: char) {
        self.text.push(c);
    }

    fn execute(&mut self, byte: u8) {
        if matches!(byte, b'\n' | b'\r' | b'\t') {
            self.text.push(char::from(byte));
        }
    }

    // Interpret only foreground styling. Do not forward terminal controls,
    // hyperlinks, cursor movement or clipboard operations into the GUI.
    fn csi_dispatch(&mut self, params: &Params, intermediates: &[u8], ignore: bool, action: char) {
        if action != 'm' || ignore || !intermediates.is_empty() {
            return;
        }
        let mut params = params.iter().filter_map(|p| p.first().copied());
        while let Some(code) = params.next() {
            let color = match code {
                0 | 39 => None,
                30..=37 => Some(Self::indexed_color((code - 30) as u8)),
                90..=97 => Some(Self::indexed_color((code - 90 + 8) as u8)),
                38 | 48 => {
                    let mut byte = || params.next().and_then(|n| u8::try_from(n).ok());
                    match byte() {
                        Some(2) => {
                            let (Some(r), Some(g), Some(b)) = (byte(), byte(), byte()) else {
                                return;
                            };
                            if code == 48 {
                                continue;
                            }
                            Some(Color32::from_rgb(r, g, b))
                        }
                        Some(5) => {
                            let Some(index) = byte() else { return };
                            if code == 48 {
                                continue;
                            }
                            Some(Self::indexed_color(index))
                        }
                        _ => return,
                    }
                }
                _ => continue,
            };
            if let Some((at, prior)) = self.colors.last_mut()
                && *at == self.text.len()
            {
                *prior = color;
            } else {
                self.colors.push((self.text.len(), color));
            }
        }
    }
}

impl RenderedCellText {
    const VIRTUALIZE_LINE_THRESHOLD: usize = 64;

    // ANSI's default and bright colors, the 6×6×6 cube and the gray ramp.
    fn indexed_color(index: u8) -> Color32 {
        match index {
            0..=15 => {
                const COLORS: [[u8; 3]; 16] = [
                    [0, 0, 0],
                    [205, 49, 49],
                    [13, 188, 121],
                    [229, 229, 16],
                    [36, 114, 200],
                    [188, 63, 188],
                    [17, 168, 205],
                    [229, 229, 229],
                    [102, 102, 102],
                    [241, 76, 76],
                    [35, 209, 139],
                    [245, 245, 67],
                    [59, 142, 234],
                    [214, 112, 214],
                    [41, 184, 219],
                    [255, 255, 255],
                ];
                let [r, g, b] = COLORS[usize::from(index)];
                Color32::from_rgb(r, g, b)
            }
            16..=231 => {
                let i = usize::from(index - 16);
                let steps = [0, 95, 135, 175, 215, 255];
                Color32::from_rgb(steps[i / 36], steps[(i / 6) % 6], steps[i % 6])
            }
            232..=255 => Color32::from_gray(8 + (index - 232) * 10),
        }
    }

    pub fn new(text: String) -> Self {
        let mut rendered = Self::default();
        if text.contains('\x1b') {
            rendered.text.reserve(text.len());
            Parser::new().advance(&mut rendered, text.as_bytes());
        } else {
            rendered.text = text;
        }
        rendered.line_ranges = Self::index_lines(&rendered.text);
        rendered
    }

    /// Help piped through the shell is plain text. Apply the Figue palette to
    /// headings, options and argument names without changing terminal settings
    /// or inserting escape sequences into the copyable help.
    pub fn help(text: String) -> Self {
        let mut rendered = Self::new(text);
        if !rendered.colors.is_empty() {
            return rendered;
        }
        for range in &rendered.line_ranges {
            let line = &rendered.text[range.clone()];
            let mut start = range.start;
            for token in line.split_inclusive(char::is_whitespace) {
                let word = token.trim_end();
                let color = if start == range.start && word.ends_with(':') {
                    Some(Self::indexed_color(14))
                } else if word.starts_with("--") || (word.starts_with('-') && word.len() > 1) {
                    Some(Self::indexed_color(10))
                } else if word.starts_with('<') || word.starts_with('[') {
                    Some(Self::indexed_color(11))
                } else {
                    None
                };
                if let Some(color) = color {
                    rendered.colors.push((start, Some(color)));
                    rendered.colors.push((start + word.len(), None));
                }
                start += token.len();
            }
        }
        rendered
    }

    pub fn as_str(&self) -> &str {
        &self.text
    }

    fn layout(&self, ui: &Ui, font: &FontId, range: Range<usize>) -> LayoutJob {
        let mut job = LayoutJob::default();
        let mut start = range.start;
        let mut i = self.colors.partition_point(|(at, _)| *at <= start);
        while start < range.end {
            let end = self
                .colors
                .get(i)
                .map_or(range.end, |(at, _)| (*at).min(range.end));
            let color = match i.checked_sub(1).and_then(|j| self.colors[j].1) {
                Some(c) if ui.visuals().dark_mode => c,
                // Facet uses a dark-terminal palette. Retain its hue on light surfaces.
                Some(c) => Color32::from_rgb(c.r() / 2, c.g() / 2, c.b() / 2),
                None => ui.visuals().text_color(),
            };
            job.append(
                &self.text[start..end],
                0.0,
                TextFormat::simple(font.clone(), color),
            );
            start = end;
            i += 1;
        }
        job
    }

    fn content_width(&self, ui: &Ui, font: &FontId) -> f32 {
        let scale = ui.ctx().pixels_per_point();
        let mut cached = self
            .measured_width
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some((previous, density, width)) = &*cached
            && previous == font
            && *density == scale
        {
            return *width;
        }
        // Measure all line extents once without laying out the entire document.
        // A long line outside the viewport must still set the horizontal scroll range.
        let width = ui.fonts_mut(|fonts| {
            let digit = fonts.glyph_width(font, '0');
            self.line_ranges
                .iter()
                .map(|range| {
                    let line = &self.text[range.clone()];
                    if line.is_ascii() && !line.contains('\t') {
                        line.len() as f32 * digit
                    } else {
                        line.chars().map(|ch| fonts.glyph_width(font, ch)).sum()
                    }
                })
                .fold(0.0, f32::max)
                .ceil()
        });
        *cached = Some((font.clone(), scale, width));
        width
    }

    pub fn show(&self, ui: &mut Ui, scroll: ScrollArea) -> ScrollAreaOutput<()> {
        let font = TextStyle::Monospace.resolve(ui.style());
        let scroll = scroll.auto_shrink([false, true]);
        let label = |job| {
            Label::new(job)
                .selectable(true)
                .wrap_mode(TextWrapMode::Extend)
        };
        if self.line_ranges.len() <= Self::VIRTUALIZE_LINE_THRESHOLD {
            return scroll.show(ui, |ui| {
                ui.add(label(self.layout(ui, &font, 0..self.text.len())));
            });
        }
        let width = self.content_width(ui, &font);
        let row_height = ui.text_style_height(&TextStyle::Monospace);
        ui.scope(|ui| {
            // show_rows includes the parent's spacing when calculating scroll offsets.
            ui.spacing_mut().item_spacing.y = 0.0;
            scroll.show_rows(ui, row_height, self.line_ranges.len(), |ui, range| {
                ui.set_min_width(width);
                for line in &self.line_ranges[range] {
                    if line.is_empty() {
                        ui.add_space(row_height);
                    } else {
                        ui.add(label(self.layout(ui, &font, line.clone())));
                    }
                }
            })
        })
        .inner
    }

    fn index_lines(text: &str) -> Vec<Range<usize>> {
        if text.is_empty() {
            return Vec::new();
        }
        let mut ranges = Vec::new();
        let mut start = 0;
        for (index, byte) in text.bytes().enumerate() {
            if byte == b'\n' {
                let end = if index > start && text.as_bytes()[index - 1] == b'\r' {
                    index - 1
                } else {
                    index
                };
                ranges.push(start..end);
                start = index + 1;
            }
        }
        if start < text.len() {
            let end = if text.ends_with('\r') {
                text.len() - 1
            } else {
                text.len()
            };
            ranges.push(start..end);
        }
        ranges
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::Context;
    use eframe::egui::Pos2;
    use eframe::egui::RawInput;
    use eframe::egui::Rect;
    use eframe::egui::Shape;
    use eframe::egui::vec2;

    #[test]
    fn help_colors_headings_and_flags_without_altering_copied_text() {
        let help = "Usage: ct command [OPTIONS]\n  --flag <VALUE>  Description";
        let rendered = RenderedCellText::help(help.into());
        assert_eq!(rendered.as_str(), help);
        for label in ["Usage:", "--flag", "<VALUE>"] {
            assert!(
                rendered
                    .colors
                    .iter()
                    .any(|(index, color)| color.is_some() && help[*index..].starts_with(label))
            );
        }
    }

    #[test]
    fn indexes_lf_and_crlf_lines_faithfully() {
        let rendered = RenderedCellText::new("first\r\nsecond\n\nfourth\n".to_owned());
        let lines: Vec<&str> = rendered
            .line_ranges
            .iter()
            .map(|range| &rendered.text[range.clone()])
            .collect();
        assert_eq!(lines, ["first", "second", "", "fourth"]);
    }

    #[test]
    fn facet_colors_render_without_leaking_terminal_controls_into_copy() -> eyre::Result<()> {
        use cloud_terrastodon_app::CliOutput;
        use cloud_terrastodon_app::OutputFormat;
        use teamy_cancellation::CancellationToken;

        CancellationToken::new().with_scope(|scope| {
            let value = CliOutput::facet(vec![("café".to_owned(), 42)]);
            for format in [OutputFormat::FacetPretty, OutputFormat::Text] {
                let rendered =
                    RenderedCellText::new(value.render_styled_preview(format, &scope)?.unwrap());
                assert!(rendered.as_str().contains("café"));
                assert!(!rendered.as_str().contains('\x1b'));
                let mut frame = Context::default().run_ui(RawInput::default(), |ui| {
                    rendered.show(ui, ScrollArea::both());
                });
                frame.textures_delta.clear();
                assert!(
                    frame.shapes.iter().any(|shape| {
                        let Shape::Text(text) = &shape.shape else {
                            return false;
                        };
                        text.galley
                            .job
                            .sections
                            .windows(2)
                            .any(|s| s[0].format.color != s[1].format.color)
                    }),
                    "{format:?} displayed no foreground changes"
                );
            }
            let links = RenderedCellText::new(
                "\x1b]8;;https://example.invalid\x1b\\link\x1b]8;;\x1b\\\n\x1b[31mred\x1b[0m"
                    .into(),
            );
            assert_eq!(links.as_str(), "link\nred");
            Ok(())
        })
    }

    #[test]
    fn horizontal_extent_stays_fixed_when_the_longest_row_scrolls_out_of_view() {
        let text = format!("{}\n{}end", "a".repeat(230), "short\n\n".repeat(500));
        let rendered = RenderedCellText::new(text);
        let context = Context::default();
        let draw = |offset| {
            let mut dimensions = None;
            let mut frame = context.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 400.0))),
                    ..Default::default()
                },
                |ui| {
                    let area = rendered.show(
                        ui,
                        ScrollArea::both()
                            .max_height(260.0)
                            .vertical_scroll_offset(offset),
                    );
                    dimensions = Some((area.inner_rect.width(), area.content_size.x));
                },
            );
            frame.textures_delta.clear();
            dimensions.unwrap()
        };
        let top = draw(0.0);
        let middle = draw(6_500.0);
        assert!(top.0 > 750.0 && top.1 > top.0);
        assert_eq!(top, middle);
    }

    #[test]
    fn virtualizes_large_text_previews_to_visible_rows() {
        let text = (0..1_000)
            .map(|index| format!(r#"  "entry_{index:04}": "value_{index:04}","#))
            .collect::<Vec<_>>()
            .join("\n");
        let rendered = RenderedCellText::new(text);
        let context = Context::default();
        let mut frame = context.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 400.0))),
                ..Default::default()
            },
            |ui| {
                rendered.show(
                    ui,
                    ScrollArea::both()
                        .id_salt("virtualized-text")
                        .max_height(240.0)
                        .min_scrolled_height(240.0),
                );
            },
        );
        frame.textures_delta.clear();
        let text_shapes = frame
            .shapes
            .iter()
            .filter(|clipped| matches!(clipped.shape, Shape::Text(_)))
            .count();
        assert!(
            text_shapes > 0 && text_shapes < 80,
            "expected only visible rows to be shaped out of 1,000 lines, got {text_shapes}"
        );
    }
}
