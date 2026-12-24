use crate::stream_arrival::StreamArrival;
use eframe::egui::CollapsingHeader;
use eframe::egui::Ui;
use facet::Def;
use facet::DynValueKind;
use facet::Facet;
use facet_reflect::Peek;
use facet_reflect::PeekDynamicValue;
use facet_reflect::PeekStruct;
use jiff::Timestamp;
use std::borrow::Cow;
use std::path::PathBuf;

/// A read-only view of a Facet value for inventory columns and object details.
#[derive(Clone, Copy)]
pub struct ReflectedValue<'a>(Peek<'a, 'static>, Option<&'a StreamArrival>);

impl<'a, T: Facet<'static>> From<&'a T> for ReflectedValue<'a> {
    fn from(value: &'a T) -> Self {
        Self::new(value)
    }
}

impl<'a> ReflectedValue<'a> {
    #[must_use]
    pub fn new(value: &'a impl Facet<'static>) -> Self {
        Self::from_peek(Peek::new(value))
    }

    #[must_use]
    pub fn from_peek(value: Peek<'a, 'static>) -> Self {
        Self(value, None)
    }

    #[must_use]
    pub fn peek(self) -> Peek<'a, 'static> {
        self.0
    }

    #[must_use]
    pub fn with_arrival(mut self, arrival: Option<&'a StreamArrival>) -> Self {
        self.1 = arrival;
        self
    }

    #[must_use]
    pub fn arrival_ordinal(self) -> Option<usize> {
        self.1.map(|arrival| arrival.ordinal)
    }

    #[must_use]
    pub fn field(self, name: &str) -> Option<Self> {
        if let Ok(dynamic) = self.0.into_dynamic_value() {
            return dynamic.object_get(name).map(Self::from_peek);
        }
        let record = self.0.into_struct().ok()?;
        let field = record.ty().fields.iter().find(|field| field.name == name)?;
        if field.is_sensitive() {
            return None;
        }
        record.field_by_name(name).ok().map(Self::from_peek)
    }

    #[must_use]
    pub fn get<T: Facet<'static>>(self) -> Option<&'a T> {
        self.0.get().ok()
    }

    /// Resolve nested column paths through the same sensitive-field boundary as details.
    #[must_use]
    pub fn column(self, path: &str) -> Option<Self> {
        let mut value = self;
        if let Some(arrival) = self.1 {
            match path {
                StreamArrival::ORDINAL => return Some(Self::new(&arrival.ordinal)),
                StreamArrival::RECEIVED => return Some(Self::new(&arrival.received_at)),
                _ => {}
            }
        }
        let mut remaining = path;
        while !remaining.is_empty() {
            value = value.table_value()?;
            if let Some(field) = value.field(remaining) {
                return Some(field);
            }
            let (name, rest) = remaining.split_once('.')?;
            if rest.is_empty() {
                return None;
            }
            value = value.field(name)?;
            remaining = rest;
        }
        Some(value)
    }

    /// Compute a generic numeric or lowercase-text sort key for this value.
    #[must_use]
    pub fn table_sort_key(self) -> (Option<i128>, String) {
        let Some(value) = self.table_value() else {
            return (None, String::new());
        };
        let number = value
            .get::<usize>()
            .map(|&number| number as i128)
            .or_else(|| value.get::<u64>().map(|&number| i128::from(number)))
            .or_else(|| value.get::<u32>().map(|&number| i128::from(number)))
            .or_else(|| value.get::<u16>().map(|&number| i128::from(number)))
            .or_else(|| value.get::<u8>().map(|&number| i128::from(number)))
            .or_else(|| value.get::<isize>().map(|&number| number as i128))
            .or_else(|| value.get::<i64>().map(|&number| i128::from(number)))
            .or_else(|| value.get::<i32>().map(|&number| i128::from(number)))
            .or_else(|| value.get::<i16>().map(|&number| i128::from(number)))
            .or_else(|| value.get::<i8>().map(|&number| i128::from(number)))
            .or_else(|| {
                value
                    .get::<Timestamp>()
                    .map(|timestamp| timestamp.as_nanosecond())
            })
            .or_else(|| {
                let dynamic = value.dynamic()?;
                dynamic
                    .as_i64()
                    .map(i128::from)
                    .or_else(|| dynamic.as_u64().map(i128::from))
                    .or_else(|| dynamic.array_len().map(|len| len as i128))
            });
        if number.is_some() {
            (number, String::new())
        } else {
            (
                None,
                value
                    .table_text()
                    .map_or_else(String::new, |text| text.to_lowercase()),
            )
        }
    }

    /// Produce a compact cell label without exposing the contents of nested records.
    #[must_use]
    pub fn table_text(self) -> Option<String> {
        let mut value = self.table_value()?;
        for _ in 0..8 {
            if let Ok(dynamic) = value.0.into_dynamic_value() {
                return match dynamic.kind() {
                    DynValueKind::String => dynamic.as_str().map(str::to_owned),
                    DynValueKind::Bool => dynamic.as_bool().map(|value| value.to_string()),
                    DynValueKind::Number => facet_json::peek_to_string(dynamic.peek()).ok(),
                    _ => None,
                };
            }
            if let Some(timestamp) = value.get::<Timestamp>() {
                return Some(timestamp.to_string());
            }
            if let Some(path) = value.get::<PathBuf>() {
                return Some(path.display().to_string());
            }
            if matches!(value.0.shape().def, Def::Scalar) && value.0.shape().vtable.has_display() {
                return Some(value.0.to_string());
            }
            if let Some(text) = Self::scalar_proxy_text(value.0) {
                return Some(text);
            }
            value = if let Ok(record) = value.0.into_struct() {
                let [field] = record.ty().fields else {
                    return None;
                };
                value.field(field.name)?.table_value()?
            } else if let Ok(enumeration) = value.0.into_enum() {
                let variant = enumeration.active_variant().ok()?;
                return variant
                    .data
                    .fields
                    .is_empty()
                    .then(|| variant.name.to_owned());
            } else {
                return None;
            };
        }
        None
    }

    /// Convert a type with a scalar Facet proxy (such as `#[facet(proxy = String)]`)
    /// to its wire display text without exposing internal representation fields.
    #[must_use]
    pub fn scalar_proxy_text(value: Peek<'_, 'static>) -> Option<String> {
        let proxy = value.shape().effective_proxy(Some("json"))?;
        if !matches!(proxy.shape.def, Def::Scalar) {
            return None;
        }
        let proxied = value
            .custom_serialization_from_shape_with_format(Some("json"))
            .ok()??;
        proxied.with_peek(|peek| peek.shape().vtable.has_display().then(|| peek.to_string()))
    }

    #[must_use]
    pub fn table_value(self) -> Option<Self> {
        let mut value = self;
        for _ in 0..8 {
            value = if let Ok(option) = value.0.into_option() {
                Self::from_peek(option.value()?)
            } else if let Ok(pointer) = value.0.into_pointer() {
                Self::from_peek(pointer.borrow_inner()?)
            } else {
                return Some(value);
            };
        }
        None
    }

    #[must_use]
    pub fn dynamic(self) -> Option<PeekDynamicValue<'a, 'static>> {
        self.table_value()?.0.into_dynamic_value().ok()
    }

    /// Summarize a compound value without serializing its contents into a cell.
    #[must_use]
    pub fn table_compound_summary(self) -> Option<String> {
        let value = self.table_value()?.0;
        if let Ok(dynamic) = value.into_dynamic_value() {
            return dynamic
                .array_len()
                .map(|len| format!("{len} items"))
                .or_else(|| dynamic.object_len().map(|len| format!("{len} fields")));
        }
        if let Ok(map) = value.into_map() {
            return Some(format!("{} entries", map.len()));
        }
        if let Ok(list) = value.into_list_like() {
            return Some(format!("{} items", list.len()));
        }
        value.into_struct().ok()?;
        Some(value.shape().effective_name().to_owned())
    }

    /// Render a generic collapsible inspector tree respecting `#[facet(sensitive)]`.
    pub fn show_generic_tree(self, ui: &mut Ui) {
        show_generic_root(ui, self.0);
    }
}

fn show_generic_root(ui: &mut Ui, value: Peek<'_, 'static>) {
    if let Ok(dynamic) = value.into_dynamic_value() {
        show_generic_dynamic(ui, dynamic, None, 0);
    } else if let Some(text) = ReflectedValue::scalar_proxy_text(value) {
        ui.label(text);
    } else if let Ok(record) = value.into_struct() {
        show_generic_record(ui, record, 0);
    } else {
        show_generic_field(ui, value, value.shape().effective_name(), 0);
    }
}

fn show_generic_record(ui: &mut Ui, record: PeekStruct<'_, 'static>, depth: usize) {
    for (index, field) in record.ty().fields.iter().enumerate() {
        let label = field.effective_name().replace('_', " ");
        if field.is_sensitive() {
            ui.label(format!("{label} · Redacted"));
        } else if let Ok(value) = record.field(index) {
            show_generic_field(ui, value, &label, depth);
        }
    }
}

fn show_generic_field(ui: &mut Ui, value: Peek<'_, 'static>, label: &str, depth: usize) {
    if depth >= 8 {
        ui.label(format!("{label} · {}", value.shape().effective_name()));
        return;
    }
    if let Ok(dynamic) = value.into_dynamic_value() {
        show_generic_dynamic(ui, dynamic, Some(label), depth);
    } else if let Ok(option) = value.into_option() {
        if let Some(inner) = option.value() {
            show_generic_field(ui, inner, label, depth + 1);
        } else {
            ui.label(format!("{label} · —"));
        }
    } else if let Ok(path) = value.get::<PathBuf>() {
        ui.horizontal_wrapped(|ui| {
            ui.strong(label);
            ui.label(path.display().to_string());
        });
    } else if let Ok(map) = value.into_map() {
        CollapsingHeader::new(format!("{label} ({})", map.len())).show(ui, |ui| {
            let mut entries: Vec<_> = map
                .iter()
                .enumerate()
                .map(|(index, (key, entry_value))| {
                    let key_label = if matches!(key.shape().def, Def::Scalar) {
                        key.to_string()
                    } else {
                        format!("Entry {}", index + 1)
                    };
                    (key_label, entry_value)
                })
                .collect();
            entries.sort_unstable_by(|(left, _), (right, _)| left.cmp(right));
            for (index, (key, entry_value)) in entries.into_iter().enumerate() {
                ui.push_id(index, |ui| {
                    show_generic_field(ui, entry_value, &key, depth + 1);
                });
            }
        });
    } else if let Ok(list) = value.into_list_like() {
        CollapsingHeader::new(format!("{label} ({})", list.len())).show(ui, |ui| {
            for (index, child) in list.iter().enumerate() {
                ui.push_id(index, |ui| {
                    let item_label = (index + 1).to_string();
                    show_generic_field(ui, child, &item_label, depth + 1);
                });
            }
        });
    } else if let Ok(pointer) = value.into_pointer()
        && let Some(inner) = pointer.borrow_inner()
    {
        show_generic_field(ui, inner, label, depth + 1);
    } else if let Some(text) = ReflectedValue::scalar_proxy_text(value) {
        ui.horizontal_wrapped(|ui| {
            ui.strong(label);
            ui.label(text);
        });
    } else if let Ok(record) = value.into_struct() {
        if let [field] = record.ty().fields
            && !field.is_sensitive()
            && let Ok(inner) = record.field(0)
        {
            show_generic_field(ui, inner, label, depth + 1);
        } else {
            CollapsingHeader::new(label).show(ui, |ui| {
                show_generic_record(ui, record, depth + 1);
            });
        }
    } else if let Ok(enumeration) = value.into_enum()
        && let Ok(variant) = enumeration.active_variant()
    {
        let title = format!("{label} · {}", variant.name);
        if variant.data.fields.is_empty() {
            ui.label(title);
        } else {
            CollapsingHeader::new(title).show(ui, |ui| {
                for (index, field) in variant.data.fields.iter().enumerate() {
                    let field_label = field.effective_name().replace('_', " ");
                    if field.is_sensitive() {
                        ui.label(format!("{field_label} · Redacted"));
                    } else if let Ok(Some(child)) = enumeration.field(index) {
                        show_generic_field(ui, child, &field_label, depth + 1);
                    }
                }
            });
        }
    } else if value.shape().vtable.has_display() {
        ui.horizontal_wrapped(|ui| {
            ui.strong(label);
            ui.label(value.to_string());
        });
    } else {
        ui.label(format!("{label} · {}", value.shape().effective_name()));
    }
}

fn show_generic_dynamic(
    ui: &mut Ui,
    value: PeekDynamicValue<'_, 'static>,
    label: Option<&str>,
    depth: usize,
) {
    if let Some(entries) = value.object_iter() {
        let count = entries.len();
        let show_entries = |ui: &mut Ui| {
            for (key, child) in entries {
                ui.push_id(key, |ui| show_generic_field(ui, child, key, depth + 1));
            }
        };
        if let Some(label) = label {
            CollapsingHeader::new(format!("{label} ({count})")).show(ui, show_entries);
        } else if count == 0 {
            ui.label("Empty object");
        } else {
            show_entries(ui);
        }
    } else if let Some(items) = value.array_iter() {
        let title = format!("{} ({})", label.unwrap_or("Items"), items.len());
        CollapsingHeader::new(title).show(ui, |ui| {
            for (index, child) in items.enumerate() {
                ui.push_id(index, |ui| {
                    let item_label = (index + 1).to_string();
                    show_generic_field(ui, child, &item_label, depth + 1);
                });
            }
        });
    } else {
        let text = value.as_str().map(Cow::Borrowed).unwrap_or_else(|| {
            Cow::Owned(
                facet_json::peek_to_string(value.peek())
                    .unwrap_or_else(|_| format!("{:?}", value.kind())),
            )
        });
        if let Some(label) = label {
            ui.horizontal_wrapped(|ui| {
                ui.strong(label);
                ui.label(text);
            });
        } else {
            ui.label(text);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Facet)]
    struct ProtectedRecord {
        label: String,
        path: PathBuf,
        #[facet(sensitive)]
        credential: String,
    }

    #[test]
    fn inventory_projection_cannot_read_a_sensitive_field() {
        let record = ProtectedRecord {
            label: "Synthetic record".to_owned(),
            path: PathBuf::from("workspace/example"),
            credential: "synthetic-secret".to_owned(),
        };
        let value = ReflectedValue::new(&record);
        assert_eq!(
            value
                .field("label")
                .and_then(ReflectedValue::get::<String>)
                .map(String::as_str),
            Some("Synthetic record")
        );
        assert!(value.field("credential").is_none());
        let optional = Some(record);
        let value = ReflectedValue::new(&optional);
        assert!(value.column("credential").is_none());
        assert_eq!(
            value
                .column("label")
                .and_then(ReflectedValue::table_text)
                .as_deref(),
            Some("Synthetic record")
        );
        assert_eq!(
            value
                .column("path")
                .and_then(ReflectedValue::table_text)
                .as_deref(),
            Some("workspace/example")
        );
    }

    #[test]
    fn reflected_inventory_counts_sort_numerically() {
        let mut counts = [10usize, 2, 100, 21, 0];
        counts.sort_by_cached_key(|value| ReflectedValue::new(value).table_sort_key());
        assert_eq!(counts, [0, 2, 10, 21, 100]);
    }
}
