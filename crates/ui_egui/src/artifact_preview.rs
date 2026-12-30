use crate::diagnostic_artifacts::LIMIT;
use crate::searchable_text;
use cloud_terrastodon_app::OutputFormat;
use cloud_terrastodon_app::output::write_facet_peek;
use cloud_terrastodon_ui_shell::reflected_object_format::ReflectedObjectFormat;
use cloud_terrastodon_ui_shell::reflected_object_inspector::ReflectedObjectInspector;
use cloud_terrastodon_ui_shell::reflected_value::ReflectedValue;
use eframe::egui::Id;
use eframe::egui::Key;
use eframe::egui::ScrollArea;
use eframe::egui::Ui;
use facet_reflect::Peek;
use facet_value::Value;
use std::sync::OnceLock;

pub(crate) struct ArtifactPreview {
    raw: String,
    value: Option<Value>,
    json: OnceLock<String>,
    pretty: OnceLock<String>,
}

impl ArtifactPreview {
    pub fn new(bytes: &[u8]) -> Self {
        let truncated = bytes.len() > LIMIT;
        let bytes = &bytes[..bytes.len().min(LIMIT)];
        let mut raw = if !bytes.contains(&0) && (std::str::from_utf8(bytes).is_ok() || truncated) {
            String::from_utf8_lossy(bytes).into_owned()
        } else {
            let mut hex = String::from("Binary preview · first 1024 bytes at most\n");
            for line in bytes[..bytes.len().min(1024)].chunks(16) {
                hex.push_str(&format!("{line:02x?}\n"));
            }
            hex
        };
        let value = if truncated {
            raw.push_str("\n… Preview limited to 32 MiB");
            None
        } else {
            facet_json::from_slice::<Value>(bytes).ok()
        };
        Self {
            raw,
            value,
            json: OnceLock::new(),
            pretty: OnceLock::new(),
        }
    }

    fn row(&self, index: usize) -> Option<(&Value, usize)> {
        let rows = self
            .value
            .as_ref()?
            .as_object()?
            .get("data")?
            .as_object()?
            .get("rows")?
            .as_array()?;
        Some((rows.get(index)?, rows.len()))
    }

    pub fn show(&self, ui: &mut Ui, id: Id, entry: Option<usize>) {
        let Some(value) = &self.value else {
            searchable_text::show(ui, id, &self.raw);
            return;
        };
        let mut mode = ui
            .data(|d| d.get_temp::<&'static str>(id))
            .unwrap_or(if entry.is_some() { "Rows" } else { "Rich" });
        if matches!(mode, "Rich" | "Rows")
            && ui.input(|i| i.modifiers.command && i.key_pressed(Key::F))
        {
            mode = "JSON";
        }
        ui.horizontal_wrapped(|ui| {
            for label in ["Rich", "JSON", "Facet Pretty", "Text", "Rows"] {
                if label != "Rows" || entry.is_some() {
                    ui.selectable_value(&mut mode, label, label);
                }
            }
        });
        ui.data_mut(|d| d.insert_temp(id, mode));
        let key = id.with(mode);
        if mode == "Rows" {
            let index = entry.unwrap_or_default();
            let Some((_, count)) = self.row(index) else {
                ui.label("Entry unavailable in data.rows.");
                return;
            };
            let mut selected = ui.data(|d| d.get_temp::<usize>(key)).unwrap_or(index);
            let height = ui.spacing().interact_size.y;
            let mut scroll = ScrollArea::vertical().id_salt(key).max_height(125.);
            if ui.data(|d| d.get_temp::<usize>(key)).is_none() {
                scroll = scroll.vertical_scroll_offset(
                    (index as f32 * (height + ui.spacing().item_spacing.y) - 45.).max(0.),
                );
            }
            scroll.show_rows(ui, height, count, |ui, range| {
                for i in range {
                    ui.selectable_value(&mut selected, i, format!("data.rows[{i}]"));
                }
            });
            ui.data_mut(|d| d.insert_temp(key, selected));
            if let Some((row, _)) = self.row(selected) {
                ui.strong(format!("Entry {selected}"));
                ReflectedObjectInspector::show_body(
                    ui,
                    key.with(selected),
                    ReflectedValue::new(row),
                    ReflectedObjectFormat::Rich,
                    ui.available_height(),
                );
            }
        } else if mode == "Rich" {
            ReflectedObjectInspector::show_body(
                ui,
                key,
                ReflectedValue::new(value),
                ReflectedObjectFormat::Rich,
                ui.available_height(),
            );
        } else {
            let text = match mode {
                "JSON" => self.json.get_or_init(|| {
                    facet_json::to_string_pretty(value).unwrap_or_else(|e| e.to_string())
                }),
                "Facet Pretty" => self.pretty.get_or_init(|| {
                    let mut buf = Vec::new();
                    match write_facet_peek(Peek::new(value), OutputFormat::FacetPretty, &mut buf) {
                        Ok(()) => strip_ansi_escapes::strip_str(String::from_utf8_lossy(&buf)),
                        Err(e) => e.to_string(),
                    }
                }),
                _ => &self.raw,
            };
            searchable_text::show(ui, key, text);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn content_detection_and_zero_based_jump() {
        let preview = ArtifactPreview::new(br#"{"data":{"rows":[[0],[1],[2],[3],[4],[5]]}}"#);
        assert_eq!(
            facet_json::to_string(preview.row(5).unwrap().0).unwrap(),
            "[5]"
        );
        assert!(preview.row(6).is_none());
        assert!(ArtifactPreview::new(b"text").value.is_none());
        assert!(ArtifactPreview::new(&[0xff; 4096]).raw.len() < 5000);
    }
}
