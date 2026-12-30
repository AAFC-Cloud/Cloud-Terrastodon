use crate::reflected_table_column::ReflectedTableColumn;
use crate::reflected_table_link::ReflectedTableLink;
use crate::reflected_table_semantics::ReflectedTableSemantics;
use crate::reflected_value::ReflectedValue;
use crate::response_tooltip::ResponseTooltip;
use eframe::egui::Button;
use eframe::egui::ComboBox;
use eframe::egui::Id;
use eframe::egui::TextEdit;
use eframe::egui::Ui;
use std::borrow::Cow;

/// A column predicate filter evaluated against Facet-reflected table rows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TableFilter {
    field: Cow<'static, str>,
    predicate: &'static str,
    value: String,
}

impl TableFilter {
    const PREDICATES: [&'static str; 14] = [
        "equals",
        "does not equal",
        "contains",
        "does not contain",
        "starts with",
        "ends with",
        "is true",
        "is false",
        "is empty",
        "is not empty",
        ">",
        "<",
        ">=",
        "<=",
    ];

    #[must_use]
    pub fn matches(&self, row: ReflectedValue<'_>) -> bool {
        self.matches_text(
            row.column(self.field.as_ref())
                .and_then(ReflectedValue::table_text),
        )
    }

    #[must_use]
    pub fn matches_with<O, S>(&self, row: ReflectedValue<'_>, semantics: &S) -> bool
    where
        O: ReflectedTableLink,
        S: ReflectedTableSemantics<O>,
    {
        self.matches_text(
            row.column(self.field.as_ref())
                .and_then(|value| semantics.table_text(value)),
        )
    }

    fn matches_text(&self, text: Option<String>) -> bool {
        let Some(text) = text else {
            return self.predicate == "is empty";
        };
        let value = text.to_lowercase();
        let needle = self.value.to_lowercase();
        match self.predicate {
            "is true" => value == "true",
            "is false" => value == "false",
            "is empty" => value.is_empty(),
            "is not empty" => !value.is_empty(),
            "equals" => value == needle,
            "does not equal" => value != needle,
            "contains" => value.contains(&needle),
            "does not contain" => !value.contains(&needle),
            "starts with" => value.starts_with(&needle),
            "ends with" => value.ends_with(&needle),
            op => {
                let (Ok(a), Ok(b)) = (value.parse::<f64>(), needle.parse::<f64>()) else {
                    return false;
                };
                match op {
                    ">" => a > b,
                    "<" => a < b,
                    ">=" => a >= b,
                    "<=" => a <= b,
                    _ => false,
                }
            }
        }
    }

    pub fn controls<O>(
        ui: &mut Ui,
        id: Id,
        columns: &[ReflectedTableColumn<O>],
    ) -> (Vec<Self>, bool) {
        let Some(first) = columns.first() else {
            return (vec![], false);
        };
        let draft_id = id.with("draft");
        let mut filters = ui.data(|d| d.get_temp::<Vec<Self>>(id)).unwrap_or_default();
        let mut draft = ui.data(|d| d.get_temp::<(usize, Self)>(draft_id));
        let mut remove = None;
        let mut changed = false;
        filters.retain(|f| columns.iter().any(|col| col.field == f.field));
        for (index, filter) in filters.iter().enumerate() {
            let column = columns
                .iter()
                .find(|col| col.field == filter.field)
                .unwrap_or(first);
            let label = format!("{} {} {}", column.label, filter.predicate, filter.value);
            if ui
                .add(Button::new(label.trim_end()).corner_radius(12))
                .tooltip_above("Edit filter")
                .clicked()
            {
                draft = Some((index, filter.clone()));
            }
            if ui
                .small_button("×")
                .tooltip_above("Remove filter")
                .clicked()
            {
                remove = Some(index);
            }
        }
        if let Some(index) = remove {
            filters.remove(index);
            draft = None;
            changed = true;
        }
        if ui
            .add(Button::new("+ Add filter").corner_radius(12))
            .tooltip_above("All filters must match")
            .clicked()
        {
            draft = Some((
                filters.len(),
                Self {
                    field: first.field.clone(),
                    predicate: "equals",
                    value: String::new(),
                },
            ));
        }
        let mut close = false;
        if let Some((index, edit)) = &mut draft {
            let selected = columns
                .iter()
                .find(|col| col.field == edit.field)
                .unwrap_or(first);
            ComboBox::from_id_salt(id.with("field"))
                .selected_text(selected.label.as_ref())
                .show_ui(ui, |ui| {
                    for field in columns {
                        ui.selectable_value(
                            &mut edit.field,
                            field.field.clone(),
                            field.label.as_ref(),
                        );
                    }
                });
            ComboBox::from_id_salt(id.with("predicate"))
                .selected_text(edit.predicate)
                .show_ui(ui, |ui| {
                    for predicate in Self::PREDICATES {
                        ui.selectable_value(&mut edit.predicate, predicate, predicate);
                    }
                });
            if edit.predicate.starts_with("is ") {
                edit.value.clear();
            } else {
                ui.add(
                    TextEdit::singleline(&mut edit.value)
                        .id(id.with("value"))
                        .hint_text("Value")
                        .desired_width(120.),
                );
            }
            let valid = if matches!(edit.predicate, ">" | "<" | ">=" | "<=") {
                edit.value.parse::<f64>().is_ok_and(f64::is_finite)
            } else {
                edit.predicate.starts_with("is ") || !edit.value.is_empty()
            };
            if ui.add_enabled(valid, Button::new("Apply")).clicked() {
                if let Some(existing) = filters.get_mut(*index) {
                    *existing = edit.clone();
                } else {
                    filters.push(edit.clone());
                }
                close = true;
                changed = true;
            }
            close |= ui.button("Cancel").clicked();
        }
        ui.data_mut(|d| {
            if let Some(edit) = draft.filter(|_| !close) {
                d.insert_temp(draft_id, edit);
            } else {
                d.remove::<(usize, Self)>(draft_id);
            }
            if changed {
                d.insert_temp(id, filters.clone());
            }
        });
        (filters, changed)
    }
}

#[test]
fn reflected_filters_match_boolean_text_and_numeric_fields() {
    #[derive(facet::Facet)]
    struct Row {
        present: bool,
        name: String,
        count: usize,
        #[facet(sensitive)]
        secret: String,
    }
    let row = Row {
        present: true,
        name: "Alpha".into(),
        count: 12,
        secret: "private".into(),
    };
    let matches = |field: &'static str, predicate, value: &str| {
        TableFilter {
            field: Cow::Borrowed(field),
            predicate,
            value: value.into(),
        }
        .matches((&row).into())
    };
    assert!(
        matches("present", "is true", "")
            && matches("name", "contains", "LP")
            && matches("count", ">", "9")
    );
    assert!(!matches("present", "is false", "") && !matches("count", "<", "10"));
    assert!(!matches("secret", "contains", "private"));
}
