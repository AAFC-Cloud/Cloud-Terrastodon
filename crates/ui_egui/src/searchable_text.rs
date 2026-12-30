use eframe::egui::Id;
use eframe::egui::Key;
use eframe::egui::Label;
use eframe::egui::Modifiers;
use eframe::egui::RichText;
use eframe::egui::ScrollArea;
use eframe::egui::TextEdit;
use eframe::egui::TextFormat;
use eframe::egui::TextStyle;
use eframe::egui::Ui;
use eframe::egui::text::LayoutJob;
use std::sync::Arc;

/// Search positions refer to the original UTF-8 text; no document data is persisted.
#[derive(Clone, Default)]
struct Search {
    query: String,
    starts: Arc<Vec<usize>>,
    matches: Arc<Vec<(usize, usize)>>,
    current: usize,
    identity: (usize, usize),
}

pub(crate) fn show(ui: &mut Ui, id: Id, text: &str) {
    let mut state = ui.data(|d| d.get_temp::<Search>(id)).unwrap_or_default();
    let focus = ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::F));
    let mut jump = false;
    let identity = (text.as_ptr() as usize, text.len());
    ui.horizontal_wrapped(|ui| {
        let response = ui.add(
            TextEdit::singleline(&mut state.query)
                .id(id.with("query"))
                .hint_text("Find (Ctrl+F)")
                .desired_width(165.),
        );
        if focus {
            response.request_focus();
        }
        if identity != state.identity || state.starts.is_empty() {
            state.starts = Arc::new(
                std::iter::once(0)
                    .chain(text.match_indices('\n').map(|(offset, _)| offset + 1))
                    .collect(),
            );
        }
        if response.changed() || identity != state.identity {
            state.identity = identity;
            state.current = 0;
            state.matches = Arc::new(if state.query.is_empty() {
                Vec::new()
            } else {
                let mut line = 0;
                let mut start = 0;
                text.match_indices(&state.query)
                    .take(100_000)
                    .map(|(offset, _)| {
                        line += text[start..offset].bytes().filter(|b| *b == b'\n').count();
                        start = offset;
                        (line, offset)
                    })
                    .collect()
            });
            jump = true;
        }
        let n = state.matches.len();
        if n > 0 {
            ui.label(format!(
                "{} / {n}{}",
                state.current + 1,
                if n == 100_000 { "+" } else { "" }
            ));
            let enter = response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            let backwards = ui.input(|i| i.modifiers.shift);
            if ui.button("Previous").clicked() || enter && backwards {
                state.current = (state.current + n - 1) % n;
                jump = true;
            }
            if ui.button("Next").clicked() || enter && !backwards {
                state.current = (state.current + 1) % n;
                jump = true;
            }
            if enter {
                response.request_focus();
            }
        } else if !state.query.is_empty() {
            ui.weak("No matches");
        }
        if !state.query.is_empty() && ui.button("Clear").clicked() {
            state = Search::default();
        }
    });
    let active = state.matches.get(state.current).copied();
    let height = ui.text_style_height(&TextStyle::Monospace);

    let mut scroll = ScrollArea::both()
        .id_salt(id.with("body"))
        .auto_shrink([false, false]);
    if jump && let Some((line, offset)) = active {
        let col = text[..offset]
            .rsplit('\n')
            .next()
            .unwrap_or("")
            .chars()
            .count();
        let width = ui
            .painter()
            .layout_no_wrap(
                "x".into(),
                TextStyle::Monospace.resolve(ui.style()),
                ui.visuals().text_color(),
            )
            .size()
            .x;
        scroll = scroll
            .vertical_scroll_offset(
                (line as f32 * (height + ui.spacing().item_spacing.y)
                    - ui.available_height() * 0.35)
                    .max(0.),
            )
            .horizontal_scroll_offset((col as f32 * width - ui.available_width() * 0.3).max(0.));
    }
    scroll.show_rows(ui, height, state.starts.len(), |ui, range| {
        for line in range {
            let start = state.starts[line];
            let end = state.starts.get(line + 1).copied().unwrap_or(text.len());
            let Some(body) = text.get(start..end) else {
                continue;
            };
            let body = body.trim_end_matches(['\r', '\n']);
            if let Some((_, offset)) = active.filter(|(i, _)| *i == line) {
                let offset = offset.saturating_sub(start);
                if let Some(matched) = body.get(offset..offset + state.query.len()) {
                    let format = TextFormat::simple(
                        TextStyle::Monospace.resolve(ui.style()),
                        ui.visuals().text_color(),
                    );
                    let mut job = LayoutJob::default();
                    job.append(&body[..offset], 0., format.clone());
                    job.append(
                        matched,
                        0.,
                        TextFormat {
                            background: ui.visuals().selection.bg_fill,
                            ..format.clone()
                        },
                    );
                    job.append(&body[offset + matched.len()..], 0., format);
                    ui.add(Label::new(job).extend().selectable(true));
                    continue;
                }
            }
            ui.add(
                Label::new(RichText::new(body).monospace())
                    .extend()
                    .selectable(true),
            );
        }
    });
    ui.data_mut(|d| d.insert_temp(id, state));
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::Context;
    use eframe::egui::Event;
    use eframe::egui::RawInput;
    #[test]
    fn shortcut_finds_utf8_across_lines() {
        let ctx = Context::default();
        let id = Id::new("preview");
        let frame = |events| {
            let mut out = ctx.run_ui(
                RawInput {
                    events,
                    ..Default::default()
                },
                |ui| show(ui, id, "xé\nxxé"),
            );
            out.textures_delta.clear();
        };
        frame(vec![Event::Key {
            key: Key::F,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::COMMAND,
        }]);
        frame(vec![Event::Text("é".to_owned())]);
        let state = ctx.data(|d| d.get_temp::<Search>(id)).unwrap();
        assert_eq!(state.matches.as_slice(), &[(0, 1), (1, 6)]);
    }
}
