use eframe::egui::Label;
use eframe::egui::RichText;
use eframe::egui::ScrollArea;
use eframe::egui::TextStyle;
use eframe::egui::TextWrapMode;
use eframe::egui::Ui;
use std::ops::Range;

/// Pre-indexed text preview that virtualizes monospace line shaping for large outputs.
pub(super) struct RenderedCellText {
    text: String,
    line_ranges: Vec<Range<usize>>,
}

impl RenderedCellText {
    const VIRTUALIZE_LINE_THRESHOLD: usize = 64;

    pub fn new(text: String) -> Self {
        let line_ranges = Self::index_lines(&text);
        Self { text, line_ranges }
    }

    pub fn as_str(&self) -> &str {
        &self.text
    }

    pub fn show(&self, ui: &mut Ui, scroll: ScrollArea) {
        if self.line_ranges.len() <= Self::VIRTUALIZE_LINE_THRESHOLD {
            scroll.show(ui, |ui| {
                ui.add(
                    Label::new(RichText::new(&self.text).monospace())
                        .selectable(true)
                        .wrap_mode(TextWrapMode::Extend),
                );
            });
            return;
        }
        let row_height = ui.text_style_height(&TextStyle::Monospace);
        scroll.show_rows(ui, row_height, self.line_ranges.len(), |ui, range| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for line in &self.line_ranges[range] {
                ui.add(
                    Label::new(RichText::new(&self.text[line.clone()]).monospace())
                        .selectable(true)
                        .wrap_mode(TextWrapMode::Extend),
                );
            }
        });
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
