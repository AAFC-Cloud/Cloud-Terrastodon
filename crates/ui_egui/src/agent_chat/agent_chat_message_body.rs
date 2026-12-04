use crate::reflected_table_sort::ReflectedTableSort;
use crate::terminal_text_style::TerminalTextStyle;
use eframe::egui::Frame;
use eframe::egui::Grid;
use eframe::egui::Label;
use eframe::egui::RichText;
use eframe::egui::ScrollArea;
use eframe::egui::Stroke;
use eframe::egui::TextStyle;
use eframe::egui::Ui;
use eframe::egui::epaint::text::VariationCoords;
use eframe::egui::text::LayoutJob;
use eframe::egui::text::TextFormat;
use teamy_tracing::gui::escape_display;

pub(super) fn plain_message_text(text: &str) -> String {
    if text.contains('\x1b') {
        escape_display(&strip_ansi_escapes::strip_str(text))
    } else {
        escape_display(text)
    }
}

pub(super) fn show_terminal_text(ui: &mut Ui, text: &str) {
    if !text.contains('\x1b') {
        ui.add(Label::new(escape_display(text)).selectable(true).wrap());
        return;
    }
    Frame::new()
        .fill(TerminalTextStyle::BACKGROUND)
        .corner_radius(5)
        .inner_margin(8.0)
        .show(ui, |ui| {
            let font = TextStyle::Monospace.resolve(ui.style());
            let layout =
                TerminalTextStyle::default().layout_job(text, &font, TerminalTextStyle::FOREGROUND);
            ui.add(Label::new(layout).selectable(true).wrap());
        });
}

pub(crate) fn show_markdown(ui: &mut Ui, text: &str) {
    let text = plain_message_text(&text.replace("\r\n", "\n"));
    let mut lines = text.lines().enumerate().peekable();
    while let Some((line_index, line)) = lines.next() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            ui.add_space(4.0);
            continue;
        }
        if let Some((marker, width, language)) = fence(trimmed) {
            let mut code = Vec::new();
            for (_, next) in lines.by_ref() {
                let next_trimmed = next.trim();
                let closing = next_trimmed.chars().take_while(|&c| c == marker).count();
                if closing >= width && next_trimmed.len() == closing {
                    break;
                }
                code.push(next);
            }
            Frame::new()
                .fill(ui.visuals().faint_bg_color)
                .corner_radius(5)
                .inner_margin(8.0)
                .show(ui, |ui| {
                    if !language.is_empty() {
                        ui.label(RichText::new(language).small().weak());
                    }
                    ui.add(
                        Label::new(RichText::new(code.join("\n")).monospace())
                            .selectable(true)
                            .wrap(),
                    );
                });
            continue;
        }
        let hashes = trimmed.bytes().take_while(|&byte| byte == b'#').count();
        if (1..=6).contains(&hashes)
            && let Some(title) = trimmed[hashes..].strip_prefix(' ')
        {
            let job = inline_job(ui, title.trim(), true, Some(23.0 - hashes as f32 * 1.5));
            ui.add(Label::new(job).selectable(true).wrap());
            continue;
        }
        if let Some(heading) = lines.peek().and_then(|(_, next)| table_header(line, next)) {
            lines.next();
            let mut rows = Vec::new();
            while let Some(row) = lines.peek().and_then(|(_, next)| table_cells(next)) {
                rows.push(row);
                lines.next();
            }
            show_table(ui, line_index, &heading, &mut rows);
            continue;
        }
        if trimmed.len() >= 3
            && ['-', '*', '_'].into_iter().any(|marker| {
                trimmed
                    .chars()
                    .all(|character| character == marker || character == ' ')
                    && trimmed
                        .chars()
                        .filter(|&character| character == marker)
                        .count()
                        >= 3
            })
        {
            ui.separator();
            continue;
        }
        if let Some(quote) = trimmed.strip_prefix('>') {
            Frame::new()
                .fill(ui.visuals().faint_bg_color)
                .inner_margin(6.0)
                .show(ui, |ui| {
                    let job = inline_job(ui, quote.trim_start(), false, None);
                    ui.add(Label::new(job).selectable(true).wrap());
                });
            continue;
        }
        let line = if let Some(item) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
            .or_else(|| trimmed.strip_prefix("+ "))
        {
            format!("• {item}")
        } else {
            trimmed.to_owned()
        };
        let job = inline_job(ui, &line, false, None);
        ui.add(Label::new(job).selectable(true).wrap());
    }
}

fn fence(line: &str) -> Option<(char, usize, &str)> {
    let marker = line.chars().next().filter(|&c| c == '`' || c == '~')?;
    let width = line.chars().take_while(|&c| c == marker).count();
    (width >= 3).then(|| (marker, width, line[width..].trim()))
}

fn table_header<'a>(header: &'a str, separator: &str) -> Option<Vec<&'a str>> {
    let heading = table_cells(header)?;
    let columns = table_cells(separator)?;
    if heading.len() != columns.len()
        || !columns.into_iter().all(|column| {
            let rule = column.trim_matches(':');
            !rule.is_empty() && rule.bytes().all(|byte| byte == b'-')
        })
    {
        return None;
    }
    Some(heading)
}

fn table_cells(line: &str) -> Option<Vec<&str>> {
    let line = line.trim();
    let mut cells = Vec::new();
    let mut start = 0;
    let mut escaped = false;
    let mut delimiters = 0;
    for (index, byte) in line.bytes().enumerate() {
        if escaped {
            escaped = false;
        } else if byte == b'\\' {
            escaped = true;
        } else if byte == b'|' {
            if index != 0 {
                cells.push(line[start..index].trim());
            }
            start = index + 1;
            delimiters += 1;
        }
    }
    if start < line.len() {
        cells.push(line[start..].trim());
    }
    (delimiters > 0 && !cells.is_empty()).then_some(cells)
}

fn show_table(ui: &mut Ui, id: usize, heading: &[&str], rows: &mut [Vec<&str>]) {
    let columns = heading.len();
    let column_width = (ui.available_width() / columns as f32).clamp(92.0, 320.0);
    let sort_id = ui.make_persistent_id(("markdown-table-sort", id));
    let mut sort = ui
        .data(|data| data.get_temp::<ReflectedTableSort>(sort_id))
        .filter(|sort| sort.column < columns)
        .unwrap_or(ReflectedTableSort::UNSORTED);
    if sort.column < columns {
        rows.sort_by_cached_key(|row| {
            let text = row.get(sort.column).copied().unwrap_or_default();
            sort.text_key(&inline_job(ui, text, false, None).text)
        });
        if sort.descending {
            rows.reverse();
        }
    }
    ScrollArea::horizontal()
        .id_salt(("markdown-table-scroll", id))
        .show(ui, |ui| {
            Grid::new(("markdown-table", id))
                .num_columns(columns)
                .max_col_width(column_width)
                .spacing([14.0, 5.0])
                .striped(true)
                .show(ui, |ui| {
                    for (column, &label) in heading.iter().enumerate() {
                        let label = inline_job(ui, label, false, None).text;
                        sort.show_header(ui, &label, column, sort_id);
                    }
                    ui.end_row();
                    for row in rows {
                        for column in 0..columns {
                            let text = row.get(column).copied().unwrap_or_default();
                            let job = inline_job(ui, text, false, None);
                            ui.add(Label::new(job).selectable(true).wrap());
                        }
                        ui.end_row();
                    }
                });
        });
}

fn inline_job(ui: &Ui, mut text: &str, strong: bool, font_size: Option<f32>) -> LayoutJob {
    let mut format = TextFormat::simple(
        TextStyle::Body.resolve(ui.style()),
        ui.visuals().text_color(),
    );
    if let Some(font_size) = font_size {
        format.font_id.size = font_size;
    }
    if strong {
        format.coords = VariationCoords::new([("wght", 650.0)]);
    }
    let mut job = LayoutJob::default();
    while let Some(offset) = text.find(['\\', '`', '*', '_', '~']) {
        job.append(&text[..offset], 0.0, format.clone());
        text = &text[offset..];
        if let Some(after_escape) = text.strip_prefix('\\') {
            if let Some(escaped) = after_escape
                .chars()
                .next()
                .filter(char::is_ascii_punctuation)
            {
                let (character, remaining) = after_escape.split_at(escaped.len_utf8());
                job.append(character, 0.0, format.clone());
                text = remaining;
                continue;
            }
        } else if let Some(delimiter) = ["**", "__", "~~", "`", "*", "_"]
            .into_iter()
            .find(|&delimiter| text.starts_with(delimiter))
        {
            let remainder = &text[delimiter.len()..];
            if let Some((content, following)) = remainder.split_once(delimiter)
                && !content.is_empty()
                && (delimiter == "`"
                    || (!content.starts_with(char::is_whitespace)
                        && !content.ends_with(char::is_whitespace)))
                && !(delimiter.starts_with('_')
                    && (job.text.ends_with(char::is_alphanumeric)
                        || following.starts_with(char::is_alphanumeric)))
            {
                let mut inline = format.clone();
                match delimiter {
                    "**" | "__" => inline.coords = VariationCoords::new([("wght", 650.0)]),
                    "`" => {
                        inline.font_id = TextStyle::Monospace.resolve(ui.style());
                        inline.background = ui.visuals().code_bg_color;
                    }
                    "~~" => inline.strikethrough = Stroke::new(1.0, inline.color),
                    _ => inline.italics = true,
                }
                job.append(content, 0.0, inline);
                text = following;
                continue;
            }
        }
        job.append(&text[..1], 0.0, format.clone());
        text = &text[1..];
    }
    job.append(text, 0.0, format);
    job
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distinguishes_tables_from_pipe_text_and_preserves_escaped_cells() {
        assert_eq!(
            table_header("| Name | Result |", "| :--- | ---: |"),
            Some(vec!["Name", "Result"]),
        );
        assert_eq!(table_header("Name | Result", "Another | Sentence"), None);
        assert_eq!(
            table_cells(r"| one \| two | three |"),
            Some(vec![r"one \| two", "three"]),
        );
    }

    #[test]
    fn plain_message_preserves_markdown_while_removing_terminal_codes() {
        assert_eq!(
            plain_message_text("**Failure**\n\x1b[38;5;246m(see details)\x1b[0m"),
            "**Failure**\n(see details)",
        );
    }
}
