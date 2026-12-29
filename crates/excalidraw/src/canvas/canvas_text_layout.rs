use super::CanvasTypeface;
use super::canvas_font::CanvasFont;
use eyre::Result;
use eyre::ensure;
use unicode_segmentation::UnicodeSegmentation;

/// Resolve soft line breaks in world units. The unwrapped source stays in
/// originalText, so resizing never edits or discards the user's wording.
pub(super) struct CanvasTextLayout {
    pub text: String,
    pub width: f64,
    pub height: f64,
}

impl CanvasTextLayout {
    /// Preserve a recognisable prefix on even a one-line card. Keep whole
    /// graphemes, including joined emoji, in the visible portion.
    pub fn abbreviated(line: &str, size: f64, limit: f64) -> Result<String> {
        let width = CanvasFont::measure(size)?;
        let mut used = width("…");
        let mut end = 0;
        for cluster in line.graphemes(true) {
            used += width(cluster);
            if used > limit {
                break;
            }
            end += cluster.len();
        }
        Ok(format!("{}…", line[..end].trim_end()))
    }

    pub fn measure(source: &str, font_size: f64, line_height: f64, limit: f64) -> Result<Self> {
        Self::measure_in(source, font_size, line_height, limit, CanvasTypeface::Sans)
    }
    pub fn measure_in(
        source: &str,
        font_size: f64,
        line_height: f64,
        limit: f64,
        family: CanvasTypeface,
    ) -> Result<Self> {
        ensure!(
            font_size > 0. && font_size.is_finite() && line_height > 0. && line_height.is_finite(),
            "Invalid text metrics"
        );
        let width = CanvasFont::measure_family(font_size, family)?;
        let limit = limit.max(1.);
        let mut longest = 0_f64;
        let mut text = String::with_capacity(source.len());
        for (index, line) in source.split('\n').enumerate() {
            if index > 0 {
                text.push('\n');
            }
            let mut used = 0.;
            let mut space = String::new();
            let line = line.strip_suffix('\r').unwrap_or(line);
            for word in line.split_word_bounds() {
                if word.chars().all(char::is_whitespace) {
                    space.push_str(word);
                    continue;
                }
                let word_width = width(word);
                let gap = width(&space);
                if used != 0. && used + gap + word_width > limit {
                    longest = longest.max(used);
                    text.push('\n');
                    used = 0.;
                } else {
                    text.push_str(&space);
                    used += gap;
                }
                space.clear();
                if word_width <= limit {
                    text.push_str(word);
                    used += word_width;
                    continue;
                }
                // A long address or unbroken word can wrap, but an accent
                // or a multi-codepoint emoji must stay with its base.
                for cluster in word.graphemes(true) {
                    let advance = width(cluster);
                    if used != 0. && used + advance > limit {
                        longest = longest.max(used);
                        text.push('\n');
                        used = 0.;
                    }
                    text.push_str(cluster);
                    used += advance;
                }
            }
            text.push_str(&space);
            longest = longest.max(used + width(&space));
        }
        let height = text.split('\n').count() as f64 * font_size * line_height;
        ensure!(
            longest.is_finite() && height.is_finite(),
            "Text dimensions are out of range"
        );
        Ok(Self {
            text,
            width: longest.max(1.),
            height,
        })
    }
}
