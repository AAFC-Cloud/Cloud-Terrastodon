use crate::reflected_table_sort::ReflectedTableSort;
use crate::terminal_text_style::TerminalTextStyle;
use eframe::egui::Align;
use eframe::egui::Frame;
use eframe::egui::Label;
use eframe::egui::Layout;
use eframe::egui::Response;
use eframe::egui::RichText;
use eframe::egui::ScrollArea;
use eframe::egui::Stroke;
use eframe::egui::TextEdit;
use eframe::egui::TextStyle;
use eframe::egui::Ui;
use eframe::egui::epaint::text::VariationCoords;
use eframe::egui::scroll_area::DragScroll;
use eframe::egui::scroll_area::ScrollSource;
use eframe::egui::text::CCursorRange;
use eframe::egui::text::LayoutJob;
use eframe::egui::text::TextFormat;
use egui_extras::Column;
use egui_extras::TableBuilder;
use teamy_tracing::gui::escape_display;

pub(super) fn plain_message_text(text: &str) -> String {
    if text.contains('\x1b') {
        escape_display(&strip_ansi_escapes::strip_str(text))
    } else {
        escape_display(text)
    }
}

/// A read-only, syntax-highlighted text block with a local selection and copy menu.
/// Egui's TextEdit cursor treats *any* pointer press as a new selection. Preserve
/// the prior selection when the secondary button opens the menu instead.
/// Returns the text response so a surrounding bubble can avoid opening its own menu.
pub(super) fn show_copyable_layout(ui: &mut Ui, job: LayoutJob) -> Response {
    // Keep the cursor local to this widget and this exact displayed text; a changed
    // disclosure rule or result must never inherit a selection from the previous one.
    let id = ui.next_auto_id().with("copyable-read-only").with(&job.text);
    ui.skip_ahead_auto_ids(1);
    let selection_id = id.with("context-menu-selection");
    let secondary_pressed = ui.input(|input| input.pointer.secondary_pressed());
    let previous_selection = secondary_pressed
        .then(|| TextEdit::load_state(ui.ctx(), id))
        .flatten()
        .and_then(|state| state.cursor.char_range())
        .filter(|range| !range.is_empty());
    let mut text = job.text.as_str();
    let mut output = TextEdit::multiline(&mut text)
        .id(id)
        .font(TextStyle::Monospace)
        .frame(Frame::NONE)
        .margin(0)
        .desired_rows(1)
        .desired_width(f32::INFINITY)
        .layouter(&mut |ui, _, wrap_width| {
            let mut job = job.clone();
            job.wrap.max_width = wrap_width;
            ui.painter().layout_job(job)
        })
        .show(ui);
    // Egui's immutable text buffer prevents mutation, but TextEdit currently
    // reports the same AccessKit role as an editable field. Explicitly expose
    // read-only semantics while keeping selection and keyboard copying available.
    ui.ctx()
        .accesskit_node_builder(id, |node| node.set_read_only());
    if secondary_pressed && output.response.contains_pointer() {
        ui.data_mut(|data| data.insert_temp(selection_id, previous_selection));
        if let Some(selection) = previous_selection {
            output.state.cursor.set_char_range(Some(selection));
            output.state.store(ui.ctx(), id);
            output.response.request_focus();
            ui.ctx().request_repaint();
        }
    }
    // Use the selection at secondary press, not the cursor TextEdit moves when
    // the popup is opened or a menu item receives focus.
    let selection = ui
        .data(|data| data.get_temp::<Option<CCursorRange>>(selection_id))
        .flatten();
    let selected = selection.map(|range| range.slice_str(text));
    output.response.context_menu(|ui| {
        if ui
            .add_enabled(
                selected.is_some_and(|value| !value.is_empty()),
                eframe::egui::Button::new("Copy selection"),
            )
            .clicked()
            && let Some(selected) = selected
        {
            ui.ctx().copy_text(selected.to_owned());
            ui.close();
        }
        if ui.button("Copy all").clicked() {
            ui.ctx().copy_text(text.to_owned());
            ui.close();
        }
    });
    output.response.response
}

pub(super) fn show_terminal_text(ui: &mut Ui, text: &str) -> Response {
    if !text.contains('\x1b') {
        let job = LayoutJob::simple(
            escape_display(text),
            TextStyle::Monospace.resolve(ui.style()),
            ui.visuals().text_color(),
            ui.available_width(),
        );
        return show_copyable_layout(ui, job);
    }
    Frame::new()
        .fill(TerminalTextStyle::BACKGROUND)
        .corner_radius(5)
        .inner_margin(8.0)
        .show(ui, |ui| {
            let font = TextStyle::Monospace.resolve(ui.style());
            let layout =
                TerminalTextStyle::default().layout_job(text, &font, TerminalTextStyle::FOREGROUND);
            show_copyable_layout(ui, layout)
        })
        .inner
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
    if columns == 0 {
        return;
    }
    let spacing_x = ui.spacing().item_spacing.x;
    let total_spacing = spacing_x * columns.saturating_sub(1) as f32;
    let column_width = ((ui.available_width() - total_spacing) / columns as f32).clamp(92.0, 320.0);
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
    let header_height = ui.text_style_height(&TextStyle::Body).max(20.0) + 6.0;
    let min_row_height = ui.text_style_height(&TextStyle::Body) + 6.0;
    ScrollArea::horizontal()
        .id_salt(("markdown-table-scroll", id))
        .scroll_source(ScrollSource {
            scroll_bar: true,
            drag: DragScroll::Never,
            mouse_wheel: true,
        })
        .show(ui, |ui| {
            let mut builder = TableBuilder::new(ui)
                .id_salt(("markdown-table", id))
                .striped(true)
                .resizable(true)
                .vscroll(false)
                .drag_to_scroll(DragScroll::Never)
                .cell_layout(Layout::left_to_right(Align::TOP));
            for _ in 0..columns {
                builder = builder.column(
                    Column::initial(column_width)
                        .at_least(48.0)
                        .clip(true)
                        .resizable(true),
                );
            }
            builder
                .header(header_height, |mut header| {
                    for (column, &label) in heading.iter().enumerate() {
                        header.col(|ui| {
                            let label = inline_job(ui, label, false, None).text;
                            sort.show_header(ui, &label, column, sort_id);
                        });
                    }
                })
                .body(|mut body| {
                    let widths: Vec<f32> = body.widths().to_vec();
                    let row_jobs: Vec<Vec<LayoutJob>> = rows
                        .iter()
                        .map(|row| {
                            (0..columns)
                                .map(|column| {
                                    let text = row.get(column).copied().unwrap_or_default();
                                    inline_job(body.ui_mut(), text, false, None)
                                })
                                .collect()
                        })
                        .collect();
                    let heights: Vec<f32> = row_jobs
                        .iter()
                        .map(|jobs| {
                            jobs.iter()
                                .enumerate()
                                .map(|(column, job)| {
                                    let mut measured = job.clone();
                                    measured.wrap.max_width = widths
                                        .get(column)
                                        .copied()
                                        .unwrap_or(column_width)
                                        .max(16.0);
                                    body.ui_mut().painter().layout_job(measured).size().y + 6.0
                                })
                                .fold(min_row_height, f32::max)
                        })
                        .collect();
                    let spacing_y = body.ui_mut().spacing().item_spacing.y;
                    let total_body_height: f32 =
                        heights.iter().map(|height| height + spacing_y).sum();
                    // egui_extras::TableBody::heterogeneous_rows skips add_buffer when every row
                    // sits above an outer scroll area's clip rect, which collapses the body to 0px
                    // and causes scroll jumps or oscillation. Reserve the full body height upfront.
                    body.ui_mut().set_min_height(total_body_height);
                    if !body.ui_mut().clip_rect().is_positive() {
                        return;
                    }
                    body.heterogeneous_rows(heights.into_iter(), |mut row| {
                        let jobs = &row_jobs[row.index()];
                        for job in jobs {
                            row.col(|ui| {
                                ui.add(Label::new(job.clone()).selectable(true).wrap());
                            });
                        }
                    });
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
    fn secondary_click_preserves_read_only_selection_and_copies_only_on_menu_action() {
        use eframe::egui::Context;
        use eframe::egui::Event;
        use eframe::egui::Modifiers;
        use eframe::egui::OutputCommand;
        use eframe::egui::PointerButton;
        use eframe::egui::Pos2;
        use eframe::egui::RawInput;
        use eframe::egui::Rect;
        use eframe::egui::Shape;
        use eframe::egui::Vec2;
        use eframe::egui::text::CCursor;

        const TEXT: &str = "alpha βeta gamma";
        let context = Context::default();
        let draw = |events: Vec<Event>| {
            let mut response = None;
            let mut output = context.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(640.0, 320.0))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    let job = LayoutJob::simple(
                        TEXT.to_owned(),
                        TextStyle::Monospace.resolve(ui.style()),
                        ui.visuals().text_color(),
                        ui.available_width(),
                    );
                    response = Some(show_copyable_layout(ui, job));
                },
            );
            output.textures_delta.clear();
            (output, response.expect("Rendered read-only text"))
        };
        let button = |pos, button, pressed| Event::PointerButton {
            pos,
            button,
            pressed,
            modifiers: Modifiers::NONE,
        };
        let copied_text = |output: &eframe::egui::FullOutput| {
            output.platform_output.commands.iter().find_map(|command| {
                if let OutputCommand::CopyText(text) = command {
                    Some(text.clone())
                } else {
                    None
                }
            })
        };
        fn text_center(shape: &Shape, text: &str) -> Option<Pos2> {
            match shape {
                Shape::Text(item) if item.galley.text() == text => {
                    Some(item.visual_bounding_rect().center())
                }
                Shape::Vec(shapes) => shapes.iter().find_map(|item| text_center(item, text)),
                _ => None,
            }
        }
        let (_, response) = draw(Vec::new());
        let pos = response.rect.left_center() + Vec2::new(20.0, 0.0);
        draw(vec![Event::PointerMoved(pos)]);
        // Establish a nonempty Unicode selection in this exact text widget.
        context.memory_mut(|mem| mem.request_focus(response.id));
        let mut state = TextEdit::load_state(&context, response.id).unwrap_or_default();
        let selection = CCursorRange::two(CCursor::new(6), CCursor::new(10));
        state.cursor.set_char_range(Some(selection));
        state.store(&context, response.id);
        let (pressed, _) = draw(vec![button(pos, PointerButton::Secondary, true)]);
        assert_eq!(copied_text(&pressed), None);
        assert_eq!(
            TextEdit::load_state(&context, response.id).and_then(|state| state.cursor.char_range()),
            Some(selection),
        );
        let (released, _) = draw(vec![button(pos, PointerButton::Secondary, false)]);
        assert_eq!(copied_text(&released), None);
        let (menu, _) = draw(Vec::new());
        let copy_pos = menu
            .shapes
            .iter()
            .find_map(|item| text_center(&item.shape, "Copy selection"))
            .expect("Right-click opens the selection menu");
        draw(vec![Event::PointerMoved(copy_pos)]);
        let (menu_press, _) = draw(vec![button(copy_pos, PointerButton::Primary, true)]);
        assert_eq!(copied_text(&menu_press), None);
        let (menu_release, _) = draw(vec![button(copy_pos, PointerButton::Primary, false)]);
        assert_eq!(copied_text(&menu_release).as_deref(), Some("βeta"));
    }

    #[test]
    fn plain_message_preserves_markdown_while_removing_terminal_codes() {
        assert_eq!(
            plain_message_text("**Failure**\n\x1b[38;5;246m(see details)\x1b[0m"),
            "**Failure**\n(see details)",
        );
    }

    #[test]
    fn markdown_table_columns_are_resizable_by_dragging_divider() {
        use eframe::egui::Context;
        use eframe::egui::CursorIcon;
        use eframe::egui::Event;
        use eframe::egui::Modifiers;
        use eframe::egui::PointerButton;
        use eframe::egui::Pos2;
        use eframe::egui::RawInput;
        use eframe::egui::Rect;
        use eframe::egui::Shape;
        use eframe::egui::Vec2;

        let markdown = "| Name | Description |\n| --- | --- |\n| Alpha | A longer description value that wraps nicely |\n| Beta | Second row |";
        let ctx = Context::default();
        let draw = |events: Vec<Event>| {
            let mut output = ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(640.0, 320.0))),
                    events,
                    ..Default::default()
                },
                |ui| show_markdown(ui, markdown),
            );
            output.textures_delta.clear();
            output
        };

        let first = draw(Vec::new());
        fn find_x_in_shape(shape: &Shape, needle: &str) -> Option<f32> {
            match shape {
                Shape::Text(text) if text.galley.text().starts_with(needle) => {
                    Some(text.visual_bounding_rect().min.x)
                }
                Shape::Vec(shapes) => shapes
                    .iter()
                    .find_map(|child| find_x_in_shape(child, needle)),
                _ => None,
            }
        }
        let find_x = |output: &eframe::egui::FullOutput, needle: &str| {
            output
                .shapes
                .iter()
                .find_map(|clipped| find_x_in_shape(&clipped.shape, needle))
                .unwrap_or_else(|| panic!("expected rendered text {needle:?}"))
        };
        let initial_first_col_x = find_x(&first, "Name");
        let initial_second_col_x = find_x(&first, "Description");

        // Probe horizontally between column 0 and column 1 until we hit the column resize handle.
        let mut handle_pos = None;
        let probe_y = 40.0;
        let start_x = initial_first_col_x as i32;
        let end_x = (initial_second_col_x + 12.0) as i32;
        for x in (start_x..=end_x).step_by(2) {
            let candidate = Pos2::new(x as f32, probe_y);
            let probe = draw(vec![Event::PointerMoved(candidate)]);
            if probe.platform_output.cursor_icon == CursorIcon::ResizeColumn {
                handle_pos = Some(candidate);
                break;
            }
        }
        let handle = handle_pos.expect("expected a column resize handle between table columns");
        let target = Pos2::new(handle.x + 80.0, handle.y);
        let pointer_button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        draw(vec![pointer_button(handle, true)]);
        draw(vec![Event::PointerMoved(target)]);
        draw(vec![pointer_button(target, false)]);
        let after = draw(Vec::new());
        let resized_second_col_x = find_x(&after, "Description");
        assert!(
            resized_second_col_x > initial_second_col_x + 40.0,
            "expected column divider drag to widen column 0 (before={initial_second_col_x}, after={resized_second_col_x})"
        );
    }

    #[test]
    fn markdown_table_keeps_stable_height_when_scrolled_out_of_view() {
        use eframe::egui::Context;
        use eframe::egui::Pos2;
        use eframe::egui::RawInput;
        use eframe::egui::Rect;
        use eframe::egui::Vec2;

        let mut markdown = String::from(
            "Intro paragraph before the table.\n\n| Column A | Column B |\n| --- | --- |\n",
        );
        for row in 0..16 {
            markdown.push_str(&format!(
                "| Row {row} | Value {row} with enough text to wrap onto multiple lines inside a narrow bubble |\n"
            ));
        }
        markdown.push_str("\nParagraph immediately after the table.\n\n");
        for line in 0..18 {
            markdown.push_str(&format!("Trailing line {line} after the table.\n"));
        }

        let ctx = Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(560.0, 220.0));
        let run_at = |offset: f32| {
            let mut content_height = 0.0;
            let mut post_table_y = 0.0;
            let mut output = ctx.run_ui(
                RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ui| {
                    let area = ScrollArea::vertical()
                        .id_salt("markdown-table-outer-scroll")
                        .auto_shrink([false, false])
                        .vertical_scroll_offset(offset)
                        .show(ui, |ui| {
                            show_markdown(ui, &markdown);
                            let marker = ui.label("END_MARKER");
                            marker.rect.top()
                        });
                    content_height = area.content_size.y;
                    post_table_y = area.inner + offset;
                },
            );
            output.textures_delta.clear();
            (content_height, post_table_y)
        };

        // Warm up initial column widths, then capture baseline height and post-table layout Y.
        let _ = run_at(0.0);
        let (baseline_height, baseline_marker_y) = run_at(0.0);
        assert!(
            baseline_height > screen.height() * 2.5,
            "test fixture should overflow vertically (height={baseline_height})"
        );
        let max_offset = (baseline_height - screen.height()).max(0.0);
        for step in 1..=12 {
            let offset = max_offset * (step as f32 / 12.0);
            let (height, marker_y) = run_at(offset);
            assert!(
                (height - baseline_height).abs() < 1.0,
                "markdown table collapsed or jumped at scroll offset {offset}: baseline={baseline_height}, observed={height}"
            );
            assert!(
                (marker_y - baseline_marker_y).abs() < 1.0,
                "post-table content jumped at scroll offset {offset}: baseline_y={baseline_marker_y}, observed_y={marker_y}"
            );
        }
    }
}
