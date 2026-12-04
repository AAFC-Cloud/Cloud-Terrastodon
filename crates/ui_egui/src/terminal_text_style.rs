use eframe::egui::Color32;
use eframe::egui::FontId;
use eframe::egui::Stroke;
use eframe::egui::epaint::text::VariationCoords;
use eframe::egui::text::LayoutJob;
use eframe::egui::text::TextFormat;
use teamy_tracing::gui::escape_display;

/// Select Graphic Rendition (SGR) state carried across terminal text chunks and lines.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct TerminalTextStyle {
    foreground: Option<Color32>,
    background: Option<Color32>,
    bold: bool,
    italic: bool,
    underline: bool,
    inverse: bool,
    strikethrough: bool,
}

impl TerminalTextStyle {
    pub(crate) const BACKGROUND: Color32 = Color32::from_gray(30);
    pub(crate) const FOREGROUND: Color32 = Color32::from_gray(230);

    pub(crate) fn layout_job(
        &mut self,
        text: &str,
        font_id: &FontId,
        foreground: Color32,
    ) -> LayoutJob {
        let mut job = LayoutJob::default();
        self.segments(text, |chunk, style| {
            job.append(
                &escape_display(chunk),
                0.0,
                style.text_format(font_id, foreground),
            );
        });
        job
    }

    /// Scan styling and present plain segments without allocating their contents.
    /// Controls other than complete SGR sequences remain ordinary input text.
    pub(crate) fn segments<'a>(&mut self, mut text: &'a str, mut emit: impl FnMut(&'a str, Self)) {
        while let Some(start) = text.find('\x1b') {
            if start > 0 {
                emit(&text[..start], *self);
            }
            let sequence = &text[start + 1..];
            if let Some(parameters) = sequence.strip_prefix('[')
                && let Some(end) =
                    parameters.find(|c: char| !c.is_ascii_digit() && c != ';' && c != ':')
                && parameters.as_bytes()[end] == b'm'
            {
                self.apply(&parameters[..end]);
                text = &parameters[end + 1..];
            } else {
                emit(&text[start..start + 1], *self);
                text = sequence;
            }
        }
        if !text.is_empty() {
            emit(text, *self);
        }
    }

    fn text_format(self, font_id: &FontId, default_foreground: Color32) -> TextFormat {
        let foreground = self.foreground.unwrap_or(default_foreground);
        let (foreground, background) = if self.inverse {
            (self.background.unwrap_or(Self::BACKGROUND), foreground)
        } else {
            (foreground, self.background.unwrap_or(Color32::TRANSPARENT))
        };
        let mut format = TextFormat::simple(font_id.clone(), foreground);
        format.background = background;
        format.italics = self.italic;
        if self.bold {
            format.coords = VariationCoords::new([("wght", 650.0)]);
        }
        if self.underline {
            format.underline = Stroke::new(1.0, foreground);
        }
        if self.strikethrough {
            format.strikethrough = Stroke::new(1.0, foreground);
        }
        format
    }

    fn apply(&mut self, parameters: &str) {
        let mut values = parameters.split(';');
        while let Some(value) = values.next() {
            if let Some((channel, parts)) = value.split_once(':') {
                if let Some(channel @ (38 | 48)) = parse_sgr(channel) {
                    self.set_color(channel, extended_color(&mut parts.split(':'), true));
                }
                continue;
            }
            match parse_sgr(value) {
                Some(0) => *self = Self::default(),
                Some(1) => self.bold = true,
                Some(3) => self.italic = true,
                Some(4) => self.underline = true,
                Some(7) => self.inverse = true,
                Some(9) => self.strikethrough = true,
                Some(22) => self.bold = false,
                Some(23) => self.italic = false,
                Some(24) => self.underline = false,
                Some(27) => self.inverse = false,
                Some(29) => self.strikethrough = false,
                Some(color @ 30..=37) => self.foreground = Some(terminal_color(color - 30)),
                Some(39) => self.foreground = None,
                Some(color @ 40..=47) => self.background = Some(terminal_color(color - 40)),
                Some(49) => self.background = None,
                Some(color @ 90..=97) => self.foreground = Some(terminal_color(color - 82)),
                Some(color @ 100..=107) => self.background = Some(terminal_color(color - 92)),
                Some(channel @ (38 | 48)) => {
                    self.set_color(channel, extended_color(&mut values, false))
                }
                _ => {}
            }
        }
    }

    fn set_color(&mut self, channel: u8, color: Option<Color32>) {
        if let Some(color) = color {
            if channel == 38 {
                self.foreground = Some(color);
            } else {
                self.background = Some(color);
            }
        }
    }
}

fn parse_sgr(value: &str) -> Option<u8> {
    if value.is_empty() {
        Some(0)
    } else {
        value.parse().ok()
    }
}

fn extended_color<'a>(values: &mut impl Iterator<Item = &'a str>, colon: bool) -> Option<Color32> {
    match values.next().and_then(parse_sgr)? {
        2 => {
            let (red, green, blue) = (values.next()?, values.next()?, values.next()?);
            // The colon form includes an optional color-space ID before RGB.
            let (red, green, blue) = match colon.then(|| values.next()).flatten() {
                Some(fourth) if values.next().is_none() => (green, blue, fourth),
                Some(_) => return None,
                None => (red, green, blue),
            };
            Some(Color32::from_rgb(
                red.parse().ok()?,
                green.parse().ok()?,
                blue.parse().ok()?,
            ))
        }
        5 => Some(terminal_color(values.next()?.parse().ok()?)),
        _ => None,
    }
}

fn terminal_color(index: u8) -> Color32 {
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
    match index {
        0..=15 => {
            let [red, green, blue] = COLORS[usize::from(index)];
            Color32::from_rgb(red, green, blue)
        }
        16..=231 => {
            let index = index - 16;
            let channel = |value| if value == 0 { 0 } else { 55 + value * 40 };
            Color32::from_rgb(
                channel(index / 36),
                channel(index / 6 % 6),
                channel(index % 6),
            )
        }
        232..=255 => Color32::from_gray(8 + (index - 232) * 10),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::text::ByteIndex;

    #[test]
    fn paints_extended_colors_and_preserves_unsupported_controls_visibly() {
        let mut style = TerminalTextStyle::default();
        let font = FontId::monospace(13.0);
        let job = style.layout_job(
            "\x1b[38;5;246mcolored\x1b[0m plain\x1b[2J",
            &font,
            TerminalTextStyle::FOREGROUND,
        );
        assert_eq!(job.text, "colored plain\\u{1b}[2J");
        assert_eq!(
            job.format_at_byte(ByteIndex(0)).color,
            Color32::from_gray(148)
        );
        assert_eq!(
            job.format_at_byte(ByteIndex(7)).color,
            TerminalTextStyle::FOREGROUND
        );
    }

    #[test]
    fn carries_foreground_and_background_to_the_next_line_until_reset() {
        let mut style = TerminalTextStyle::default();
        style.segments("\x1b[91;48:2::10:20:30merror", |_, _| {});
        let fallback = Color32::WHITE;
        let line = style.layout_job("still red\x1b[m plain", &FontId::monospace(13.0), fallback);
        let styled = line.format_at_byte(ByteIndex(0));
        assert_eq!(styled.color, Color32::from_rgb(241, 76, 76));
        assert_eq!(styled.background, Color32::from_rgb(10, 20, 30));
        assert_eq!(line.format_at_byte(ByteIndex(9)).color, fallback);
    }
}
