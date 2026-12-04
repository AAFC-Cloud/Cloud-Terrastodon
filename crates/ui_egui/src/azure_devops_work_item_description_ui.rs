use crate::agent_chat::show_markdown;
use cloud_terrastodon_app::html_preview_text;
use eframe::egui::Label;
use eframe::egui::TextEdit;
use eframe::egui::Ui;

pub(crate) fn show_work_item_description(
    ui: &mut Ui,
    description: &mut String,
    format: Option<&str>,
    editing_enabled: bool,
) {
    show_work_item_multiline(ui, "Description", description, format, editing_enabled);
}

pub(crate) fn show_work_item_multiline(
    ui: &mut Ui,
    title: &str,
    description: &mut String,
    format: Option<&str>,
    editing_enabled: bool,
) {
    let is_markdown = format.is_some_and(|value| value.eq_ignore_ascii_case("markdown"));
    let is_html =
        !is_markdown && format.is_none_or(|value| !value.eq_ignore_ascii_case("plaintext"));
    let mode_id = ui.make_persistent_id("work-item-description-mode");
    let mut edit = ui.data_mut(|data| data.get_temp::<bool>(mode_id).unwrap_or_default());
    let label = ui
        .horizontal_wrapped(|ui| {
            let label = ui.strong(title);
            ui.selectable_value(&mut edit, false, "Preview");
            ui.selectable_value(&mut edit, true, if is_html { "Edit HTML" } else { "Edit" });
            label
        })
        .inner;
    ui.data_mut(|data| data.insert_temp(mode_id, edit));

    if edit {
        ui.add_enabled(
            editing_enabled,
            TextEdit::multiline(description)
                .desired_rows(9)
                .desired_width(f32::INFINITY),
        )
        .labelled_by(label.id);
    } else if description.trim().is_empty() {
        ui.weak("Unset");
    } else if is_markdown {
        show_markdown(ui, description);
    } else if is_html {
        ui.add(
            Label::new(html_preview_text(description))
                .selectable(true)
                .wrap(),
        );
    } else {
        ui.add(Label::new(description.as_str()).selectable(true).wrap());
    }
}
