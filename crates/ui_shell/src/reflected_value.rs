use crate::reflected_field_shape::ReflectedFieldShape;
use crate::reflected_value_kind::ReflectedValueKind;
use crate::stream_arrival::StreamArrival;
use eframe::egui::CollapsingHeader;
use eframe::egui::Ui;
use facet::Def;
use facet::DynValueKind;
use facet::Facet;
use facet::Shape;
use facet_reflect::Peek;
use facet_reflect::PeekDynamicValue;
use facet_reflect::PeekStruct;
use jiff::Timestamp;
use std::borrow::Cow;
use std::fmt::Write as _;
use std::path::PathBuf;

type FieldShapeResolver<'a> =
    dyn Fn(Peek<'_, 'static>, &str) -> Option<ReflectedFieldShape> + Sync + 'a;

/// A read-only view of a Facet value for inventory columns and object details.
#[derive(Clone, Copy)]
pub struct ReflectedValue<'a>(
    Peek<'a, 'static>,
    Option<&'a StreamArrival>,
    Option<&'a FieldShapeResolver<'a>>,
);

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

    pub(crate) fn has_field_shapes(self) -> bool {
        self.2.is_some()
    }

    #[must_use]
    pub fn from_peek(value: Peek<'a, 'static>) -> Self {
        Self(value, None, None)
    }

    /// Recover field types from the original schema of a materialized row.
    #[must_use]
    pub fn with_field_shapes(mut self, resolve: &'a FieldShapeResolver<'a>) -> Self {
        self.2 = Some(resolve);
        self
    }

    pub(crate) fn field_shape(self, name: &str) -> Option<ReflectedFieldShape> {
        self.2?(self.0, name)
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

    /// Extract a timestamp from either `jiff::Timestamp` or a Facet-reflected
    /// RFC 3339 datetime type (such as `chrono::DateTime<Utc>`).
    #[must_use]
    pub fn as_timestamp(self) -> Option<Timestamp> {
        let value = self.table_value()?;
        if let Some(timestamp) = value.get::<Timestamp>() {
            return Some(*timestamp);
        }
        let type_id = value.0.shape().type_identifier;
        if matches!(
            type_id,
            "DateTime" | "Timestamp" | "Zoned" | "OffsetDateTime"
        ) {
            let text = Self::scalar_proxy_text(value.0).or_else(|| {
                value
                    .0
                    .shape()
                    .vtable
                    .has_display()
                    .then(|| value.0.to_string())
            })?;
            if let Ok(parsed) = text.parse::<Timestamp>() {
                return Some(parsed);
            }
            if let Ok(zoned) = text.parse::<jiff::ZonedDateTime>() {
                return Some(zoned.timestamp());
            }
        }
        None
    }

    /// Extract an exact signed 128-bit integer from any primitive or dynamic integer value.
    #[must_use]
    pub fn as_i128(self) -> Option<i128> {
        let value = self.table_value()?;
        value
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
                let dynamic = value.dynamic()?;
                dynamic
                    .as_i64()
                    .map(i128::from)
                    .or_else(|| dynamic.as_u64().map(i128::from))
            })
    }

    /// Extract a floating-point value from `f32`, `f64`, or a dynamic floating-point number.
    #[must_use]
    pub fn as_f64(self) -> Option<f64> {
        let value = self.table_value()?;
        value
            .get::<f64>()
            .copied()
            .or_else(|| value.get::<f32>().map(|&number| f64::from(number)))
            .or_else(|| value.dynamic()?.as_f64())
    }

    /// Classify this value's coarse reflected kind for presentation pickers.
    #[must_use]
    pub fn kind(self) -> ReflectedValueKind {
        ReflectedValueKind::of(self)
    }

    /// True when this value contains structured children that can be recursively expanded.
    #[must_use]
    pub fn is_complex(self) -> bool {
        let Some(value) = self.table_value() else {
            return false;
        };
        let peek = value.0;
        if let Ok(dynamic) = peek.into_dynamic_value() {
            return dynamic.object_len().is_some() || dynamic.array_len().is_some();
        }
        if peek.into_map().is_ok() || peek.into_list_like().is_ok() || peek.into_result().is_ok() {
            return true;
        }
        if Self::scalar_proxy_text(peek).is_some() {
            return false;
        }
        if let Ok(record) = peek.into_struct() {
            if record.ty().fields.len() > 1 {
                return true;
            }
            if let [field] = record.ty().fields {
                if !peek.shape().is_transparent() && field.name != "0" {
                    return true;
                }
                return !field.is_sensitive()
                    && record
                        .field(0)
                        .ok()
                        .is_some_and(|child| Self::from_peek(child).is_complex());
            }
            return false;
        }
        if let Ok(enumeration) = peek.into_enum()
            && let Ok(variant) = enumeration.active_variant()
        {
            return !variant.data.fields.is_empty();
        }
        false
    }

    /// Human-readable Rust/Facet data type label for inspector tables.
    #[must_use]
    pub fn type_name_display(self) -> String {
        if let Ok(dynamic) = self.0.into_dynamic_value() {
            return match dynamic.kind() {
                DynValueKind::Null => "null".to_owned(),
                DynValueKind::Bool => "bool".to_owned(),
                DynValueKind::Number => "number".to_owned(),
                DynValueKind::String => "string".to_owned(),
                DynValueKind::Bytes => "bytes".to_owned(),
                DynValueKind::Array => format!("Array ({})", dynamic.array_len().unwrap_or(0)),
                DynValueKind::Object => format!("Object ({})", dynamic.object_len().unwrap_or(0)),
                DynValueKind::DateTime => "DateTime".to_owned(),
                DynValueKind::QName => "QName".to_owned(),
                DynValueKind::Uuid => "Uuid".to_owned(),
                other => format!("{other:?}"),
            };
        }
        Self::shape_type_name(self.0.shape())
    }

    /// Format a Facet [`Shape`] concisely as a readable type name (unwrapping pointers).
    #[must_use]
    pub fn shape_type_name(shape: &'static Shape) -> String {
        match shape.def {
            Def::Pointer(pointer) => pointer
                .pointee
                .map_or_else(|| shape.type_name().to_string(), Self::shape_type_name),
            Def::Option(option) => format!("Option<{}>", Self::shape_type_name(option.t)),
            Def::Result(result) => format!(
                "Result<{}, {}>",
                Self::shape_type_name(result.t),
                Self::shape_type_name(result.e)
            ),
            Def::List(list) => format!("Vec<{}>", Self::shape_type_name(list.t)),
            Def::Array(array) => format!("[{}; {}]", Self::shape_type_name(array.t), array.n),
            Def::Slice(slice) => format!("[{}]", Self::shape_type_name(slice.t)),
            Def::Map(map) => format!(
                "Map<{}, {}>",
                Self::shape_type_name(map.k),
                Self::shape_type_name(map.v)
            ),
            Def::Set(set) => format!("Set<{}>", Self::shape_type_name(set.t)),
            _ => shape.type_name().to_string(),
        }
    }

    /// Serialize this reflected value to compact single-line JSON while redacting `#[facet(sensitive)]` fields.
    #[must_use]
    pub fn redacted_json_compact(self) -> String {
        let mut out = String::new();
        write_redacted_json(self.0, &mut out, None, 0, None);
        out
    }

    /// Serialize this reflected value to a bounded single-line compact JSON preview
    /// while redacting `#[facet(sensitive)]` fields. Stops once `max_chars` characters
    /// are written and appends `"…"` when truncated so large objects stay fast on the UI thread.
    #[must_use]
    pub fn redacted_json_preview(self, max_chars: usize) -> String {
        if max_chars == 0 {
            return String::new();
        }
        let mut out = String::new();
        let mut remaining = max_chars.saturating_add(1);
        write_redacted_json(self.0, &mut out, None, 0, Some(&mut remaining));
        if remaining == 0 {
            out.pop();
            out.push('…');
        }
        out
    }

    /// Serialize this reflected value to indented JSON while redacting `#[facet(sensitive)]` fields.
    #[must_use]
    pub fn redacted_json_pretty(self) -> String {
        let mut out = String::new();
        write_redacted_json(self.0, &mut out, Some(0), 0, None);
        out
    }

    /// Compute a generic numeric or lowercase-text sort key for this value.
    #[must_use]
    pub fn table_sort_key(self) -> (Option<i128>, String) {
        let Some(value) = self.table_value() else {
            return (None, String::new());
        };
        let number = value
            .as_i128()
            .or_else(|| value.as_timestamp().map(Timestamp::as_nanosecond))
            .or_else(|| value.dynamic()?.array_len().map(|len| len as i128));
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

fn push_bounded_str(out: &mut String, text: &str, remaining: &mut Option<&mut usize>) -> bool {
    let Some(budget) = remaining.as_deref_mut() else {
        out.push_str(text);
        return false;
    };
    if *budget == 0 {
        return true;
    }
    for ch in text.chars() {
        if *budget == 0 {
            return true;
        }
        out.push(ch);
        *budget -= 1;
    }
    false
}

fn push_bounded_char(out: &mut String, ch: char, remaining: &mut Option<&mut usize>) -> bool {
    let Some(budget) = remaining.as_deref_mut() else {
        out.push(ch);
        return false;
    };
    if *budget == 0 {
        return true;
    }
    out.push(ch);
    *budget -= 1;
    false
}

fn budget_exhausted(remaining: &Option<&mut usize>) -> bool {
    remaining.as_deref().is_some_and(|budget| *budget == 0)
}

fn write_json_string(out: &mut String, text: &str, remaining: &mut Option<&mut usize>) {
    if push_bounded_char(out, '"', remaining) {
        return;
    }
    for ch in text.chars() {
        let truncated = match ch {
            '"' => push_bounded_str(out, "\\\"", remaining),
            '\\' => push_bounded_str(out, "\\\\", remaining),
            '\u{08}' => push_bounded_str(out, "\\b", remaining),
            '\u{0C}' => push_bounded_str(out, "\\f", remaining),
            '\n' => push_bounded_str(out, "\\n", remaining),
            '\r' => push_bounded_str(out, "\\r", remaining),
            '\t' => push_bounded_str(out, "\\t", remaining),
            c if (c as u32) < 0x20 => {
                let mut escaped = String::with_capacity(6);
                let _ = write!(escaped, "\\u{:04x}", c as u32);
                push_bounded_str(out, &escaped, remaining)
            }
            c => push_bounded_char(out, c, remaining),
        };
        if truncated {
            return;
        }
    }
    let _ = push_bounded_char(out, '"', remaining);
}

fn write_indent(out: &mut String, indent: usize, remaining: &mut Option<&mut usize>) {
    for _ in 0..indent {
        if push_bounded_str(out, "  ", remaining) {
            return;
        }
    }
}

fn write_redacted_json(
    value: Peek<'_, 'static>,
    out: &mut String,
    indent: Option<usize>,
    depth: usize,
    mut remaining: Option<&mut usize>,
) {
    if budget_exhausted(&remaining) {
        return;
    }
    if depth >= 12 {
        write_json_string(out, "...", &mut remaining);
        return;
    }
    if let Ok(option) = value.into_option() {
        match option.value() {
            Some(inner) => write_redacted_json(inner, out, indent, depth, remaining),
            None => {
                let _ = push_bounded_str(out, "null", &mut remaining);
            }
        }
        return;
    }
    if let Ok(pointer) = value.into_pointer() {
        match pointer.borrow_inner() {
            Some(inner) => write_redacted_json(inner, out, indent, depth, remaining),
            None => {
                let _ = push_bounded_str(out, "null", &mut remaining);
            }
        }
        return;
    }
    if let Ok(result) = value.into_result() {
        if let Some(ok) = result.ok() {
            write_json_entries(
                std::iter::once((Cow::Borrowed("Ok"), Some(ok))),
                out,
                indent,
                depth,
                remaining,
            );
        } else if let Some(err) = result.err() {
            write_json_entries(
                std::iter::once((Cow::Borrowed("Err"), Some(err))),
                out,
                indent,
                depth,
                remaining,
            );
        } else {
            let _ = push_bounded_str(out, "{}", &mut remaining);
        }
        return;
    }
    if let Ok(dynamic) = value.into_dynamic_value() {
        if let Some(entries) = dynamic.object_iter() {
            write_json_entries(
                entries.map(|(k, v)| (Cow::Borrowed(k), Some(v))),
                out,
                indent,
                depth,
                remaining,
            );
            return;
        }
        if let Some(items) = dynamic.array_iter() {
            write_json_items(items, out, indent, depth, remaining);
            return;
        }
        match dynamic.kind() {
            DynValueKind::Null => {
                let _ = push_bounded_str(out, "null", &mut remaining);
            }
            DynValueKind::Bool => {
                let _ = push_bounded_str(
                    out,
                    if dynamic.as_bool().unwrap_or(false) {
                        "true"
                    } else {
                        "false"
                    },
                    &mut remaining,
                );
            }
            DynValueKind::Number => {
                if let Ok(raw) = facet_json::peek_to_string(dynamic.peek()) {
                    let _ = push_bounded_str(out, &raw, &mut remaining);
                } else {
                    let _ = push_bounded_str(out, "null", &mut remaining);
                }
            }
            DynValueKind::String => {
                write_json_string(out, dynamic.as_str().unwrap_or(""), &mut remaining);
            }
            _ => {
                if let Ok(raw) = facet_json::peek_to_string(dynamic.peek()) {
                    let _ = push_bounded_str(out, &raw, &mut remaining);
                } else {
                    write_json_string(out, &format!("{:?}", dynamic.kind()), &mut remaining);
                }
            }
        }
        return;
    }
    if let Ok(&flag) = value.get::<bool>() {
        let _ = push_bounded_str(out, if flag { "true" } else { "false" }, &mut remaining);
        return;
    }
    if let Some(number) = ReflectedValue::from_peek(value).as_i128() {
        let _ = push_bounded_str(out, &number.to_string(), &mut remaining);
        return;
    }
    if let Some(number) = ReflectedValue::from_peek(value).as_f64() {
        if number.is_finite() {
            let _ = push_bounded_str(out, &number.to_string(), &mut remaining);
        } else {
            let _ = push_bounded_str(out, "null", &mut remaining);
        }
        return;
    }
    if let Ok(timestamp) = value.get::<Timestamp>() {
        write_json_string(out, &timestamp.to_string(), &mut remaining);
        return;
    }
    if let Ok(path) = value.get::<PathBuf>() {
        write_json_string(out, &path.display().to_string(), &mut remaining);
        return;
    }
    if let Some(text) = ReflectedValue::scalar_proxy_text(value) {
        write_json_string(out, &text, &mut remaining);
        return;
    }
    if let Ok(map) = value.into_map() {
        let mut entries: Vec<_> = map
            .iter()
            .enumerate()
            .map(|(index, (k, v))| {
                let key = if matches!(k.shape().def, Def::Scalar) {
                    k.to_string()
                } else {
                    format!("entry_{index}")
                };
                (Cow::<str>::Owned(key), Some(v))
            })
            .collect();
        entries.sort_unstable_by(|(left, _), (right, _)| left.cmp(right));
        write_json_entries(entries.into_iter(), out, indent, depth, remaining);
        return;
    }
    if let Ok(list) = value.into_list_like() {
        write_json_items(list.iter(), out, indent, depth, remaining);
        return;
    }
    if let Ok(record) = value.into_struct() {
        if let [field] = record.ty().fields
            && !field.is_sensitive()
            && value.shape().is_transparent()
            && let Ok(inner) = record.field(0)
        {
            write_redacted_json(inner, out, indent, depth, remaining);
            return;
        }
        let entries = record.ty().fields.iter().enumerate().filter_map(|(i, f)| {
            if f.should_skip_serializing_unconditional() {
                return None;
            }
            if f.is_sensitive() {
                Some((Cow::Borrowed(f.effective_name()), None))
            } else {
                record
                    .field(i)
                    .ok()
                    .map(|val| (Cow::Borrowed(f.effective_name()), Some(val)))
            }
        });
        write_json_entries(entries, out, indent, depth, remaining);
        return;
    }
    if let Ok(enumeration) = value.into_enum()
        && let Ok(variant) = enumeration.active_variant()
    {
        if variant.data.fields.is_empty() {
            write_json_string(out, variant.effective_name(), &mut remaining);
        } else {
            let entries = variant.data.fields.iter().enumerate().filter_map(|(i, f)| {
                if f.should_skip_serializing_unconditional() {
                    return None;
                }
                if f.is_sensitive() {
                    Some((Cow::Borrowed(f.effective_name()), None))
                } else {
                    enumeration
                        .field(i)
                        .ok()
                        .flatten()
                        .map(|val| (Cow::Borrowed(f.effective_name()), Some(val)))
                }
            });
            if push_bounded_char(out, '{', &mut remaining) {
                return;
            }
            if let Some(level) = indent {
                if push_bounded_char(out, '\n', &mut remaining) {
                    return;
                }
                write_indent(out, level + 1, &mut remaining);
            }
            write_json_string(out, variant.effective_name(), &mut remaining);
            if push_bounded_str(
                out,
                if indent.is_some() { ": " } else { ":" },
                &mut remaining,
            ) {
                return;
            }
            write_json_entries(
                entries,
                out,
                indent.map(|level| level + 1),
                depth + 1,
                remaining.as_deref_mut(),
            );
            if let Some(level) = indent {
                if push_bounded_char(out, '\n', &mut remaining) {
                    return;
                }
                write_indent(out, level, &mut remaining);
            }
            let _ = push_bounded_char(out, '}', &mut remaining);
        }
        return;
    }
    if matches!(value.shape().def, Def::Scalar) && value.shape().vtable.has_display() {
        write_json_string(out, &value.to_string(), &mut remaining);
    } else {
        write_json_string(out, value.shape().effective_name(), &mut remaining);
    }
}

fn write_json_entries<'a>(
    entries: impl Iterator<Item = (Cow<'a, str>, Option<Peek<'a, 'static>>)>,
    out: &mut String,
    indent: Option<usize>,
    depth: usize,
    mut remaining: Option<&mut usize>,
) {
    if budget_exhausted(&remaining) {
        return;
    }
    let mut entries = entries.peekable();
    if entries.peek().is_none() {
        let _ = push_bounded_str(out, "{}", &mut remaining);
        return;
    }
    if push_bounded_char(out, '{', &mut remaining) {
        return;
    }
    for (index, (key, val)) in entries.enumerate() {
        if budget_exhausted(&remaining) {
            return;
        }
        if index > 0 && push_bounded_char(out, ',', &mut remaining) {
            return;
        }
        if let Some(level) = indent {
            if push_bounded_char(out, '\n', &mut remaining) {
                return;
            }
            write_indent(out, level + 1, &mut remaining);
        }
        write_json_string(out, &key, &mut remaining);
        if push_bounded_str(
            out,
            if indent.is_some() { ": " } else { ":" },
            &mut remaining,
        ) {
            return;
        }
        match val {
            Some(inner) => write_redacted_json(
                inner,
                out,
                indent.map(|l| l + 1),
                depth + 1,
                remaining.as_deref_mut(),
            ),
            None => write_json_string(out, "<redacted>", &mut remaining),
        }
    }
    if let Some(level) = indent {
        if push_bounded_char(out, '\n', &mut remaining) {
            return;
        }
        write_indent(out, level, &mut remaining);
    }
    let _ = push_bounded_char(out, '}', &mut remaining);
}

fn write_json_items<'a>(
    items: impl Iterator<Item = Peek<'a, 'static>>,
    out: &mut String,
    indent: Option<usize>,
    depth: usize,
    mut remaining: Option<&mut usize>,
) {
    if budget_exhausted(&remaining) {
        return;
    }
    let mut items = items.peekable();
    if items.peek().is_none() {
        let _ = push_bounded_str(out, "[]", &mut remaining);
        return;
    }
    if push_bounded_char(out, '[', &mut remaining) {
        return;
    }
    for (index, item) in items.enumerate() {
        if budget_exhausted(&remaining) {
            return;
        }
        if index > 0 && push_bounded_char(out, ',', &mut remaining) {
            return;
        }
        if let Some(level) = indent {
            if push_bounded_char(out, '\n', &mut remaining) {
                return;
            }
            write_indent(out, level + 1, &mut remaining);
        }
        write_redacted_json(
            item,
            out,
            indent.map(|l| l + 1),
            depth + 1,
            remaining.as_deref_mut(),
        );
    }
    if let Some(level) = indent {
        if push_bounded_char(out, '\n', &mut remaining) {
            return;
        }
        write_indent(out, level, &mut remaining);
    }
    let _ = push_bounded_char(out, ']', &mut remaining);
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

    #[test]
    fn redacted_json_preview_bounds_output_redacts_secrets_and_renders_results() {
        let record = ProtectedRecord {
            label: "Synthetic".to_owned(),
            path: PathBuf::from("a/b"),
            credential: "top-secret-token".to_owned(),
        };
        let full = ReflectedValue::new(&record).redacted_json_compact();
        assert!(full.contains(r#""label":"Synthetic""#), "{full}");
        assert!(full.contains(r#""credential":"<redacted>""#), "{full}");
        assert!(!full.contains("top-secret-token"), "{full}");

        let exact = ReflectedValue::new(&record).redacted_json_preview(full.chars().count());
        assert_eq!(exact, full);

        let truncated = ReflectedValue::new(&record).redacted_json_preview(16);
        assert!(truncated.ends_with('…'), "{truncated}");
        assert_eq!(truncated.chars().count(), 17);

        let ok: Result<String, String> = Ok("hello".to_owned());
        assert!(ReflectedValue::new(&ok).is_complex());
        assert_eq!(
            ReflectedValue::new(&ok).redacted_json_compact(),
            r#"{"Ok":"hello"}"#
        );
    }
}
