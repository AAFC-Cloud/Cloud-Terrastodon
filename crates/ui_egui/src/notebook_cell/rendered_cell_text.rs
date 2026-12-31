use crate::terminal_text_style::TerminalTextStyle;
use eframe::egui::FontId;
use eframe::egui::Label;
use eframe::egui::ScrollArea;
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

/// Plain copyable output plus the SGR style transitions from the command renderer.
/// Only the visible lines are shaped into galleys for a large result.
#[derive(Default)]
pub(crate) struct RenderedCellText {
    /// Extra type information shown outside the copyable formatter output.
    pub schema: Option<String>,
    text: String,
    styles: Vec<(usize, TerminalTextStyle)>,
    current_style: TerminalTextStyle,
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

    // Interpret only SGR styling. Do not forward terminal controls,
    // hyperlinks, cursor movement or clipboard operations into the GUI.
    fn csi_dispatch(&mut self, params: &Params, intermediates: &[u8], ignore: bool, action: char) {
        if action != 'm' || ignore || !intermediates.is_empty() {
            return;
        }
        let previous = self.current_style;
        self.current_style.apply_vte_params(params);
        if self.current_style == previous {
            return;
        }
        if let Some((at, prior)) = self.styles.last_mut()
            && *at == self.text.len()
        {
            *prior = self.current_style;
        } else {
            self.styles.push((self.text.len(), self.current_style));
        }
    }
}

impl RenderedCellText {
    const VIRTUALIZE_LINE_THRESHOLD: usize = 64;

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

    pub fn as_str(&self) -> &str {
        &self.text
    }

    fn layout(&self, ui: &Ui, font: &FontId, range: Range<usize>) -> LayoutJob {
        let mut job = LayoutJob::default();
        let mut start = range.start;
        let mut i = self.styles.partition_point(|(at, _)| *at <= start);
        while start < range.end {
            let end = self
                .styles
                .get(i)
                .map_or(range.end, |(at, _)| (*at).min(range.end));
            let style = i
                .checked_sub(1)
                .map_or_else(TerminalTextStyle::default, |j| self.styles[j].1);
            job.append(
                &self.text[start..end],
                0.0,
                style.text_format_for_ui(font, ui),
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
    fn renders_full_sgr_attributes_and_resets_across_dark_and_light_modes() {
        use eframe::egui::Color32;
        use eframe::egui::Stroke;
        use eframe::egui::Visuals;
        use eframe::egui::epaint::text::VariationCoords;

        let input = "\x1b[33;1mUSAGE\x1b[0m:\n  \x1b[32m--flag\x1b[0m \x1b[2mdim\x1b[22m \x1b[3mitalic\x1b[23m \x1b[4munderline\x1b[24m \x1b[48;5;236;97mbadge\x1b[49;39m plain";
        let rendered = RenderedCellText::new(input.into());
        assert_eq!(
            rendered.as_str(),
            "USAGE:\n  --flag dim italic underline badge plain"
        );
        assert!(!rendered.as_str().contains('\x1b'));

        for dark in [true, false] {
            let ctx = Context::default();
            ctx.set_visuals(if dark {
                Visuals::dark()
            } else {
                Visuals::light()
            });
            let mut job = None;
            let mut frame = ctx.run_ui(RawInput::default(), |ui| {
                let font = TextStyle::Monospace.resolve(ui.style());
                job = Some(rendered.layout(ui, &font, 0..rendered.as_str().len()));
            });
            frame.textures_delta.clear();
            let job = job.unwrap();
            let section_for = |needle: &str| {
                let start = job.text.find(needle).unwrap();
                job.sections
                    .iter()
                    .find(|section| section.byte_range.start.0 == start)
                    .unwrap_or_else(|| panic!("missing section for {needle:?}"))
            };

            let usage = section_for("USAGE");
            assert_eq!(usage.format.coords, VariationCoords::new([("wght", 650.0)]));
            if dark {
                assert_eq!(usage.format.color, Color32::from_rgb(229, 229, 16));
            } else {
                assert_eq!(usage.format.color, Color32::from_rgb(114, 114, 8));
            }

            let flag = section_for("--flag");
            assert_eq!(flag.format.coords, VariationCoords::default());
            if dark {
                assert_eq!(flag.format.color, Color32::from_rgb(13, 188, 121));
            } else {
                assert_eq!(flag.format.color, Color32::from_rgb(6, 94, 60));
            }

            let dim = section_for("dim");
            let plain = section_for(" plain");
            assert_ne!(dim.format.color, plain.format.color);
            assert_eq!(dim.format.coords, VariationCoords::default());

            let italic = section_for("italic");
            assert!(italic.format.italics);
            assert!(!plain.format.italics);

            let underline = section_for("underline");
            assert_eq!(underline.format.underline.width, 1.0);
            assert_eq!(plain.format.underline, Stroke::NONE);

            let badge = section_for("badge");
            assert_eq!(badge.format.background, Color32::from_gray(48));
            assert_eq!(badge.format.color, Color32::WHITE);
            assert_eq!(plain.format.background, Color32::TRANSPARENT);
        }
    }

    #[tokio::test]
    async fn genuine_figue_help_renders_bold_and_colored_sections_with_plain_copy()
    -> eyre::Result<()> {
        use cloud_terrastodon_app::OutputFormat;
        use cloud_terrastodon_cache::WorkCache;
        use cloud_terrastodon_execution::AnonymousAuthenticationProvider;
        use cloud_terrastodon_execution::CloudTerrastodonExecutor;
        use cloud_terrastodon_shell::CloudTerrastodonShellExpression;
        use cloud_terrastodon_shell::HelpCommand;
        use cloud_terrastodon_shell::ShellVariables;
        use eframe::egui::epaint::text::VariationCoords;
        use std::sync::Arc;
        use teamy_cancellation::CancellationToken;

        CancellationToken::new()
            .with_async_scope(async |scope| {
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope.clone(),
                );
                let variables = ShellVariables::default();
                for (command, preview_path, expected_token) in [
                    ("variable set --help", vec!["variable", "set"], "<NAME>"),
                    (
                        "safety rule add --help",
                        vec!["safety", "rule", "add"],
                        "--exact-arguments",
                    ),
                ] {
                    let preview = HelpCommand {
                        command: preview_path.into_iter().map(str::to_owned).collect(),
                        short: false,
                        text: false,
                    }
                    .preview(&scope)?;
                    assert!(
                        preview.contains("\x1b["),
                        "expected ANSI in {command} preview"
                    );
                    let rendered = RenderedCellText::new(preview);
                    assert!(!rendered.as_str().contains('\x1b'));
                    assert!(rendered.as_str().contains("USAGE:"));
                    assert!(rendered.as_str().contains(expected_token));

                    let mut job = None;
                    let mut frame = Context::default().run_ui(RawInput::default(), |ui| {
                        let font = TextStyle::Monospace.resolve(ui.style());
                        job = Some(rendered.layout(ui, &font, 0..rendered.as_str().len()));
                    });
                    frame.textures_delta.clear();
                    let job = job.unwrap();
                    assert!(
                        job.sections
                            .iter()
                            .any(|s| s.format.coords == VariationCoords::new([("wght", 650.0)])),
                        "expected bold heading section from Figue for {command}"
                    );
                    assert!(
                        job.sections
                            .windows(2)
                            .any(|w| w[0].format.color != w[1].format.color),
                        "expected colored sections from Figue for {command}"
                    );

                    // Also exercise the end-to-end shell expression + NotebookCellOutput styled preview path.
                    let output = command
                        .parse::<CloudTerrastodonShellExpression>()?
                        .prepare_notebook(&executor)
                        .await?
                        .invoke_with_variables(&executor, &variables)
                        .await?;
                    let cell_rendered = RenderedCellText::new(
                        output
                            .render_styled_preview(OutputFormat::Text, &scope)?
                            .unwrap(),
                    );
                    assert_eq!(cell_rendered.as_str(), rendered.as_str());
                    assert!(!cell_rendered.styles.is_empty());
                }
                eyre::Ok(())
            })
            .await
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
