use crate::reflected_output_table::ReflectedOutputTable;
use crate::reflected_table::ReflectedTable;
use crate::reflected_table_column::ReflectedTableColumn;
use crate::reflected_value::ReflectedValue;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_shell::PickRequest;
use eframe::egui::Button;
use eframe::egui::Frame;
use eframe::egui::Key;
use eframe::egui::TextEdit;
use eframe::egui::Ui;
use eyre::Result;
use facet_reflect::Peek;
use facet_value::Value;
use tokio::sync::oneshot;

/// Interactive reflected-table picker owned by a running Notebook cell executing `pick`.
pub(crate) struct NotebookPicker {
    request: PickRequest,
    query: String,
    cursor: usize,
    focus_search: bool,
    response: Option<oneshot::Sender<CliOutput>>,
    error: Option<String>,
}

impl NotebookPicker {
    pub fn new(request: PickRequest) -> (Self, oneshot::Receiver<CliOutput>) {
        let (tx, rx) = oneshot::channel();
        (
            Self {
                request,
                query: String::new(),
                cursor: 0,
                focus_search: true,
                response: Some(tx),
                error: None,
            },
            rx,
        )
    }

    pub(crate) fn submit_index(&mut self, index: usize) -> Result<bool> {
        let chosen = self.request.select_index(index)?;
        Ok(self
            .response
            .take()
            .is_some_and(|tx| tx.send(chosen).is_ok()))
    }

    pub fn show(&mut self, ui: &mut Ui) -> bool {
        if self.response.is_none() {
            ui.weak("Submitting selection…");
            return false;
        }
        let mut cancel = false;
        let mut chosen_index = None;
        Frame::group(ui.style()).show(ui, |ui| {
            let heading = self
                .request
                .prompt
                .as_deref()
                .filter(|text| !text.trim().is_empty())
                .unwrap_or("Choose an item");
            ui.strong(heading);

            let search_response = ui.add(
                TextEdit::singleline(&mut self.query)
                    .desired_width(f32::INFINITY)
                    .hint_text("Filter choices…"),
            );
            if self.focus_search {
                search_response.request_focus();
                self.focus_search = false;
            }
            if search_response.changed() {
                self.cursor = 0;
            }

            let up = ui.input(|input| input.key_pressed(Key::ArrowUp));
            let down = ui.input(|input| input.key_pressed(Key::ArrowDown));
            let enter = ui.input(|input| input.key_pressed(Key::Enter));
            let escape = ui.input(|input| input.key_pressed(Key::Escape));

            if escape {
                cancel = true;
            }
            if up {
                self.cursor = self.cursor.saturating_sub(1);
            }
            if down {
                self.cursor = self.cursor.saturating_add(1);
            }

            let reveal = search_response.changed() || up || down;
            let (highlighted, clicked, visible_count, total) = self.show_table(ui, reveal);
            if visible_count > 0 {
                self.cursor = self.cursor.min(visible_count - 1);
            } else {
                self.cursor = 0;
                ui.weak("No matching items.");
            }
            if clicked || (enter && highlighted.is_some()) {
                chosen_index = highlighted;
            }

            if let Some(error) = &self.error {
                ui.colored_label(ui.visuals().error_fg_color, error);
            }

            ui.horizontal(|ui| {
                if ui
                    .add_enabled(highlighted.is_some(), Button::new("Select"))
                    .clicked()
                    && let Some(index) = highlighted
                {
                    chosen_index = Some(index);
                }
                if ui.button("Cancel").clicked() {
                    cancel = true;
                }
                ui.weak(format!("{visible_count} of {total}"));
            });
        });

        if let Some(index) = chosen_index {
            if let Err(error) = self.submit_index(index) {
                self.error = Some(format!("{error:#}"));
            }
        }
        cancel
    }

    fn show_table(&self, ui: &mut Ui, reveal: bool) -> (Option<usize>, bool, usize, usize) {
        let Some(peek) = self.request.input.peek_facet() else {
            return (None, false, 0, 0);
        };
        let inner = peek.innermost_peek();
        if let Ok(dynamic) = inner.get::<Value>()
            && let Some(rows) = dynamic.as_array()
        {
            let total = rows.len();
            let columns = Self::dynamic_columns(rows.as_slice());
            let (highlighted, clicked, visible) =
                ReflectedTable::new("notebook-picker-table", &columns)
                    .initially_unsorted()
                    .show_inline_picker(
                        ui,
                        240.0,
                        total,
                        &self.query,
                        |index| {
                            rows.get(index)
                                .map(Peek::new)
                                .map(ReflectedValue::from_peek)
                        },
                        self.cursor,
                        reveal,
                    );
            return (highlighted, clicked, visible, total);
        }
        if let Ok(rows) = inner.into_list_like() {
            let total = rows.len();
            let mut columns = ReflectedOutputTable::columns(rows.def().t());
            if columns.is_empty() {
                columns = Self::fallback_columns(rows.get(0));
            }
            let (highlighted, clicked, visible) =
                ReflectedTable::new("notebook-picker-table", &columns)
                    .initially_unsorted()
                    .show_inline_picker(
                        ui,
                        240.0,
                        total,
                        &self.query,
                        |index| rows.get(index).map(ReflectedValue::from_peek),
                        self.cursor,
                        reveal,
                    );
            return (highlighted, clicked, visible, total);
        }
        (None, false, 0, 0)
    }

    fn dynamic_columns(rows: &[Value]) -> Vec<ReflectedTableColumn> {
        if let Some(first) = rows.first()
            && let Some(object) = first.as_object()
        {
            let preferred = [
                "name",
                "display_name",
                "displayName",
                "title",
                "model",
                "id",
                "status",
                "size",
                "modified_at",
            ];
            let mut columns = Vec::new();
            for field in preferred {
                if object.get(field).is_some() {
                    columns.push(ReflectedTableColumn::new(field, field));
                }
            }
            if !columns.is_empty() {
                return columns;
            }
            let dynamic_columns: Vec<_> = object
                .keys()
                .take(6)
                .filter_map(|key| {
                    let key_str: &'static str = match key.as_str() {
                        "key" => "key",
                        "value" => "value",
                        "label" => "label",
                        "text" => "text",
                        "message" => "message",
                        "description" => "description",
                        "path" => "path",
                        "url" => "url",
                        _ => return None,
                    };
                    Some(ReflectedTableColumn::new(key_str, key_str))
                })
                .collect();
            if !dynamic_columns.is_empty() {
                return dynamic_columns;
            }
        }
        vec![ReflectedTableColumn::new("Value", "")]
    }

    fn fallback_columns(first: Option<Peek<'_, 'static>>) -> Vec<ReflectedTableColumn> {
        if let Some(first) = first {
            let row = ReflectedValue::from_peek(first);
            let mut columns = Vec::new();
            for field in [
                "name",
                "display_name",
                "displayName",
                "title",
                "model",
                "id",
                "text",
                "message",
            ] {
                if row.field(field).is_some() {
                    columns.push(ReflectedTableColumn::new(field, field));
                }
            }
            if !columns.is_empty() {
                return columns;
            }
        }
        vec![ReflectedTableColumn::new("Value", "")]
    }
}

#[cfg(test)]
mod tests {
    use super::NotebookPicker;
    use cloud_terrastodon_app::CliOutput;
    use cloud_terrastodon_ollama_types::OllamaModel;
    use cloud_terrastodon_ollama_types::OllamaModelName;
    use eframe::egui::Context;
    use eframe::egui::Event;
    use eframe::egui::Key;
    use eframe::egui::Modifiers;
    use eframe::egui::Pos2;
    use eframe::egui::RawInput;
    use eframe::egui::Rect;
    use eframe::egui::Shape;
    use eframe::egui::vec2;
    use eyre::Result;
    use jiff::Timestamp;

    fn sample_models() -> Result<Vec<OllamaModel>> {
        let make = |name: &str, size: u64| -> Result<OllamaModel> {
            let model_name: OllamaModelName = name.parse()?;
            Ok(OllamaModel {
                name: model_name.clone(),
                model: model_name,
                modified_at: Timestamp::UNIX_EPOCH,
                size,
                digest: format!("sha256:{name}"),
                details: None,
                capabilities: Vec::new(),
                remote_model: None,
                remote_host: None,
            })
        };
        Ok(vec![
            make("llama3.2:latest", 2_000_000_000)?,
            make("qwen2.5:7b", 4_700_000_000)?,
            make("gemma3:4b", 3_100_000_000)?,
        ])
    }

    #[test]
    fn notebook_picker_filters_and_submits_selected_model_with_enter() -> Result<()> {
        let request = cloud_terrastodon_shell::PickRequest {
            prompt: Some("Choose an Ollama model".to_owned()),
            input: CliOutput::facet(sample_models()?),
        };
        let (mut picker, mut rx) = NotebookPicker::new(request);
        let ctx = Context::default();
        ctx.global_style_mut(|style| style.animation_time = 0.0);

        let draw = |picker: &mut NotebookPicker, events| {
            let mut cancelled = false;
            let mut frame = ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 480.0))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    cancelled = picker.show(ui);
                },
            );
            frame.textures_delta.clear();
            (frame, cancelled)
        };

        // Initial render shows prompt and all 3 models.
        let (first, cancelled) = draw(&mut picker, Vec::new());
        assert!(!cancelled);
        assert!(first.shapes.iter().any(|clipped| matches!(
            &clipped.shape,
            Shape::Text(text) if text.galley.text() == "Choose an Ollama model"
        )));
        assert!(first.shapes.iter().any(|clipped| matches!(
            &clipped.shape,
            Shape::Text(text) if text.galley.text() == "qwen2.5:7b"
        )));

        // Filter to "qwen" and confirm with Enter.
        picker.query = "qwen".to_owned();
        let (_, cancelled) = draw(
            &mut picker,
            vec![Event::Key {
                key: Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
        );
        assert!(!cancelled);
        let chosen = rx.try_recv()?;
        let model = chosen
            .peek_facet()
            .unwrap()
            .innermost_peek()
            .get::<OllamaModel>()?;
        assert_eq!(model.name.as_str(), "qwen2.5:7b");
        Ok(())
    }
}
