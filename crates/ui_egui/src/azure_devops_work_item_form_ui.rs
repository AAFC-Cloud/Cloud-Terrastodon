use crate::azure_devops_work_item_description_ui::show_work_item_multiline;
use crate::azure_devops_work_item_draft::AzureDevOpsWorkItemDraft;
use cloud_terrastodon_azure::ArbitraryJson;
use cloud_terrastodon_azure_devops::AzureDevOpsProcessWorkItemField;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItem;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemFieldType;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemForm;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemFormControl;
use cloud_terrastodon_azure_devops::AzureDevOpsWorkItemIdentity;
use eframe::egui::ComboBox;
use eframe::egui::DragValue;
use eframe::egui::Label;
use eframe::egui::TextEdit;
use eframe::egui::Ui;
use eframe::emath::Numeric;
use eyre::Result;
use eyre::WrapErr;
use facet::Facet;
use std::collections::HashMap;
use std::collections::HashSet;

/// Render fields in the inherited form order. Layout nodes can make visible
/// fields read-only. Missing controls are omitted from the Rich form.
pub(crate) fn show_work_item_form(
    ui: &mut Ui,
    form: &AzureDevOpsWorkItemForm,
    item: &AzureDevOpsWorkItem,
    draft: &mut AzureDevOpsWorkItemDraft,
    editable: bool,
) {
    let Some(layout) = &form.work_item_type.layout else {
        return;
    };
    let fields: HashMap<_, _> = form
        .fields
        .iter()
        .map(|field| (field.reference_name.as_ref(), field))
        .collect();
    let mut shown = HashSet::from([
        "System.Id",
        "System.Title",
        "System.AreaPath",
        "System.IterationPath",
        "System.AssignedTo",
        "System.WorkItemType",
    ]);
    let mut system_controls: Vec<_> = layout.system_controls.iter().collect();
    system_controls.sort_by_key(|control| control.order.unwrap_or_default());
    for control in system_controls {
        if let Some(field) = control.id.as_deref().and_then(|id| fields.get(id)) {
            show_control_once(ui, control, field, item, draft, editable, &mut shown);
        }
    }
    let mut pages: Vec<_> = layout
        .pages
        .iter()
        .filter(|page| page.visible != Some(false) && page.is_contribution != Some(true))
        .collect();
    pages.sort_by_key(|page| page.order.unwrap_or_default());
    let mut first_page = true;
    for page in pages {
        let mut first_group = true;
        for section in &page.sections {
            let mut groups: Vec<_> = section
                .groups
                .iter()
                .filter(|group| group.visible != Some(false) && group.is_contribution != Some(true))
                .collect();
            groups.sort_by_key(|group| group.order.unwrap_or_default());
            for group in groups {
                let mut controls: Vec<_> = group
                    .controls
                    .iter()
                    .filter_map(|control| {
                        let id = control.id.as_deref()?;
                        let field = fields.get(id)?;
                        (control.visible != Some(false)
                            && control.is_contribution != Some(true)
                            && !shown.contains(id))
                        .then_some((control, *field))
                    })
                    .collect();
                if controls.is_empty() {
                    continue;
                }
                if first_group && !first_page && !page.label.is_empty() {
                    ui.separator();
                    ui.heading(&page.label);
                }
                first_group = false;
                first_page = false;
                if !group.label.is_empty() && controls.len() > 1 {
                    ui.add_space(8.0);
                    ui.strong(&group.label);
                }
                controls.sort_by_key(|(control, _)| control.order.unwrap_or_default());
                for (control, field) in controls {
                    show_control_once(ui, control, field, item, draft, editable, &mut shown);
                }
            }
        }
    }
}

fn show_control_once<'a>(
    ui: &mut Ui,
    control: &'a AzureDevOpsWorkItemFormControl,
    field: &AzureDevOpsProcessWorkItemField,
    item: &AzureDevOpsWorkItem,
    draft: &mut AzureDevOpsWorkItemDraft,
    editable: bool,
    shown: &mut HashSet<&'a str>,
) {
    let Some(id) = control.id.as_deref() else {
        return;
    };
    if control.visible == Some(false) || control.is_contribution == Some(true) || !shown.insert(id)
    {
        return;
    }
    let caption = control
        .label
        .as_deref()
        .filter(|label| !label.is_empty())
        .map(form_caption);
    let label = caption.as_deref().unwrap_or(&field.name);
    let editable = editable && control.read_only != Some(true) && field.read_only != Some(true);
    ui.push_id(id, |ui| match field.reference_name.as_ref() {
        "System.Description" => show_work_item_multiline(
            ui,
            label,
            &mut draft.description,
            item.multiline_fields_format.get(id).map(String::as_str),
            editable,
        ),
        "System.State" => {
            ui.horizontal_wrapped(|ui| {
                let label = ui.label(label);
                let choices = field.allowed_values.as_deref().unwrap_or_default();
                if choices.is_empty() {
                    ui.add_enabled(editable, TextEdit::singleline(&mut draft.state))
                        .labelled_by(label.id);
                } else {
                    ui.add_enabled_ui(editable, |ui| {
                        ComboBox::from_id_salt("state")
                            .selected_text(&draft.state)
                            .show_ui(ui, |ui| {
                                for choice in choices {
                                    if let Ok(text) =
                                        facet_json::from_str::<String>(choice.as_ref())
                                    {
                                        ui.selectable_value(&mut draft.state, text.clone(), text);
                                    }
                                }
                            });
                    });
                }
            });
        }
        _ => {
            if let Err(error) = show_field(ui, field, label, item, draft, editable) {
                ui.label(format!("{label} · {error}"));
            }
        }
    });
}

fn show_field(
    ui: &mut Ui,
    field: &AzureDevOpsProcessWorkItemField,
    label: &str,
    item: &AzureDevOpsWorkItem,
    draft: &mut AzureDevOpsWorkItemDraft,
    editable: bool,
) -> Result<()> {
    let saved = item
        .fields
        .field(field.reference_name.as_ref())?
        .filter(|value| value.as_ref().trim() != "null");
    let current = draft.field(&field.reference_name, saved.as_ref());
    let allowed = field
        .allowed_values
        .as_deref()
        .filter(|values| !values.is_empty());
    let supports_editing = matches!(
        field.field_type,
        AzureDevOpsWorkItemFieldType::String
            | AzureDevOpsWorkItemFieldType::PlainText
            | AzureDevOpsWorkItemFieldType::Html
            | AzureDevOpsWorkItemFieldType::Boolean
            | AzureDevOpsWorkItemFieldType::Integer
            | AzureDevOpsWorkItemFieldType::Double
    ) || allowed.is_some();
    if !editable || !supports_editing {
        ui.horizontal_wrapped(|ui| {
            ui.label(label);
            ui.add(Label::new(value_label(current)).selectable(true));
        });
        return Ok(());
    }

    let value = if let Some(allowed) = allowed
        && field.field_type != AzureDevOpsWorkItemFieldType::Boolean
    {
        ui.horizontal_wrapped(|ui| {
            ui.label(label);
            ComboBox::from_id_salt("field-value")
                .selected_text(value_label(current))
                .show_ui(ui, |ui| {
                    allowed.iter().find_map(|choice| {
                        ui.selectable_label(current == Some(choice), value_label(Some(choice)))
                            .clicked()
                            .then(|| Some(choice.clone()))
                    })
                })
                .inner
                .flatten()
        })
        .inner
    } else {
        edit_scalar(ui, field, label, current, item)?
    };
    let clear = field.required != Some(true)
        && field.field_type != AzureDevOpsWorkItemFieldType::Boolean
        && current.is_some()
        && ui.small_button("Clear").clicked();
    if let Some(value) = if clear { Some(None) } else { value } {
        draft.set_field(&field.reference_name, value, saved.as_ref());
    }
    Ok(())
}

/// Outer Option denotes a user change. Inner Option denotes a value or removal.
fn edit_scalar(
    ui: &mut Ui,
    field: &AzureDevOpsProcessWorkItemField,
    label: &str,
    current: Option<&ArbitraryJson>,
    item: &AzureDevOpsWorkItem,
) -> Result<Option<Option<ArbitraryJson>>> {
    match field.field_type {
        AzureDevOpsWorkItemFieldType::String
        | AzureDevOpsWorkItemFieldType::PlainText
        | AzureDevOpsWorkItemFieldType::Html => {
            let mut text: String = current
                .map(|value| facet_json::from_str(value.as_ref()))
                .transpose()
                .wrap_err("Value is not text")?
                .unwrap_or_default();
            let changed = if field.field_type == AzureDevOpsWorkItemFieldType::Html {
                let before = text.clone();
                show_work_item_multiline(
                    ui,
                    label,
                    &mut text,
                    item.multiline_fields_format
                        .get(field.reference_name.as_ref())
                        .map(String::as_str),
                    true,
                );
                before != text
            } else {
                let caption = ui.label(label);
                let edit = if field.field_type == AzureDevOpsWorkItemFieldType::PlainText {
                    TextEdit::multiline(&mut text).desired_rows(4)
                } else {
                    TextEdit::singleline(&mut text)
                };
                ui.add(edit.desired_width(f32::INFINITY))
                    .labelled_by(caption.id)
                    .changed()
            };
            Ok(changed.then(|| Some(ArbitraryJson::from_text(&text))))
        }
        AzureDevOpsWorkItemFieldType::Boolean => {
            let mut value: Option<bool> = current
                .map(|value| facet_json::from_str(value.as_ref()))
                .transpose()
                .wrap_err("Value is not a boolean")?;
            let before = value;
            ui.horizontal_wrapped(|ui| {
                ui.label(label);
                let summary = match value {
                    Some(true) => "True",
                    Some(false) => "False",
                    None => "Unset",
                };
                ComboBox::from_id_salt("boolean-value")
                    .selected_text(summary)
                    .show_ui(ui, |ui| {
                        if field.required != Some(true) {
                            ui.selectable_value(&mut value, None, "Unset");
                        }
                        ui.selectable_value(&mut value, Some(true), "True");
                        ui.selectable_value(&mut value, Some(false), "False");
                    });
            });
            if value == before {
                return Ok(None);
            }
            Ok(Some(
                value
                    .as_ref()
                    .map(ArbitraryJson::try_from_facet)
                    .transpose()?,
            ))
        }
        AzureDevOpsWorkItemFieldType::Integer => edit_number::<i32>(ui, label, current),
        AzureDevOpsWorkItemFieldType::Double => edit_number::<f64>(ui, label, current),
        _ => {
            ui.horizontal_wrapped(|ui| {
                ui.label(label);
                ui.add(Label::new(value_label(current)).selectable(true));
            });
            Ok(None)
        }
    }
}

fn edit_number<T: Numeric + Facet<'static> + Default>(
    ui: &mut Ui,
    label: &str,
    current: Option<&ArbitraryJson>,
) -> Result<Option<Option<ArbitraryJson>>> {
    ui.horizontal_wrapped(|ui| {
        let caption = ui.label(label);
        let changed_value = if let Some(current) = current {
            let mut number: T =
                facet_json::from_str(current.as_ref()).wrap_err("Value is not a number")?;
            ui.add(DragValue::new(&mut number))
                .labelled_by(caption.id)
                .changed()
                .then_some(number)
        } else {
            ui.small_button("Set value").clicked().then(T::default)
        };
        changed_value
            .as_ref()
            .map(ArbitraryJson::try_from_facet)
            .transpose()
            .map(|value| value.map(Some))
    })
    .inner
}

fn value_label(value: Option<&ArbitraryJson>) -> String {
    let Some(value) = value else {
        return "Unset".to_owned();
    };
    facet_json::from_str::<String>(value.as_ref())
        .ok()
        .or_else(|| {
            facet_json::from_str::<AzureDevOpsWorkItemIdentity>(value.as_ref())
                .ok()?
                .display_name
        })
        .unwrap_or_else(|| value.as_ref().to_owned())
}

// Azure DevOps process forms use Windows keyboard accelerators such as Stat&e.
fn form_caption(label: &str) -> String {
    let mut chars = label.chars().peekable();
    let mut caption = String::new();
    while let Some(c) = chars.next() {
        if c == '&' {
            if chars.next_if_eq(&'&').is_some() {
                caption.push('&');
                continue;
            }
            if chars.peek().is_some_and(|c| c.is_alphanumeric()) {
                continue;
            }
        }
        caption.push(c);
    }
    caption
}

#[test]
fn process_caption_preserves_literal_ampersands() {
    assert_eq!(form_caption("Stat&e"), "State");
    assert_eq!(form_caption("A && B & C"), "A & B & C");
}
