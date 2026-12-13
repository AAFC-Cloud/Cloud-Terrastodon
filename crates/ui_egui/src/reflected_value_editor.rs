use crate::reflected_shape_editor::ReflectedShapeEditor;
use eframe::egui::AsIdSalt;
use eframe::egui::ComboBox;
use eframe::egui::Grid;
use eframe::egui::Id;
use eframe::egui::Response;
use eframe::egui::TextEdit;
use eframe::egui::Ui;
use eyre::Result;
use eyre::eyre;
use facet::Facet;
use facet::Field;
use facet::Shape;
use facet::StructKind;
use facet::Variant;
use facet_reflect::Partial;
use facet_reflect::Poke;
use facet_reflect::PokeStruct;

/// Interactive egui form editor driven by `facet_reflect::Poke` and `Partial`.
///
/// Renders strongly typed `Facet` structs and enums directly into an aligned
/// two-column grid. Enum variant dropdowns construct the newly selected variant
/// safely through `Partial::alloc_owned`, and only the active variant's fields
/// are rendered so invalid state combinations cannot be edited or submitted.
pub(crate) struct ReflectedValueEditor<'a> {
    editors: Vec<ReflectedShapeEditor<'a>>,
    id_salt: Id,
}

impl Default for ReflectedValueEditor<'_> {
    fn default() -> Self {
        Self {
            editors: Vec::new(),
            id_salt: Id::new("reflected-value-editor"),
        }
    }
}

impl<'a> ReflectedValueEditor<'a> {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Mix an extra salt into widget IDs generated inside an already-open [`Grid`].
    pub(crate) fn with_id_salt(mut self, salt: impl AsIdSalt) -> Self {
        self.id_salt = self.id_salt.with(salt);
        self
    }

    /// Construct a new value of enum `E` at `variant_index` with default field
    /// values via `facet_reflect::Partial`, replacing `*value` safely.
    pub(crate) fn switch_enum_variant<E: Facet<'static>>(
        value: &mut E,
        variant_index: usize,
    ) -> Result<()> {
        let mut partial = Partial::alloc_owned::<E>()
            .map_err(|error| eyre!("allocating partial for {}: {error}", E::SHAPE))?;
        partial = partial
            .select_nth_variant(variant_index)
            .map_err(|error| eyre!("selecting variant {variant_index} of {}: {error}", E::SHAPE))?;
        let field_count = partial
            .selected_variant()
            .map_or(0, |variant| variant.data.fields.len());
        for field_index in 0..field_count {
            partial = partial.set_nth_field_to_default(field_index).map_err(|error| {
                eyre!(
                    "initializing default for field {field_index} of variant {variant_index} in {}: {error}",
                    E::SHAPE
                )
            })?;
        }
        let built = partial
            .build()
            .map_err(|error| eyre!("building {}: {error}", E::SHAPE))?;
        *value = built
            .materialize::<E>()
            .map_err(|error| eyre!("materializing {}: {error}", E::SHAPE))?;
        Ok(())
    }

    /// Register a `Facet` enum for dropdown variant switching using humanized
    /// variant names and doc-derived tooltips.
    pub(crate) fn with_enum<E: Facet<'static>>(self) -> Self {
        self.register_enum::<E>(None, None, None)
    }

    /// Register a `Facet` enum with custom human display labels per variant.
    pub(crate) fn with_enum_labels<E: Facet<'static>>(
        self,
        label: impl Fn(usize, &'static Variant) -> String + 'a,
    ) -> Self {
        self.register_enum::<E>(None, None, Some(Box::new(label)))
    }

    /// Register a `Facet` enum with optional visibility, enabledness, and label hooks.
    pub(crate) fn with_enum_options<E: Facet<'static>>(
        self,
        is_visible: Option<Box<dyn Fn(usize, &'static Variant) -> bool + 'a>>,
        is_enabled: Option<Box<dyn Fn(usize, &'static Variant) -> bool + 'a>>,
        label: Option<Box<dyn Fn(usize, &'static Variant) -> String + 'a>>,
    ) -> Self {
        self.register_enum::<E>(is_visible, is_enabled, label)
    }

    /// Register a custom inline widget for a specific `Facet` type `T`.
    pub(crate) fn with_custom<T: Facet<'static>>(
        mut self,
        mut show: impl FnMut(&mut Ui, &mut T) -> bool + 'a,
    ) -> Self {
        self.editors.retain(|editor| editor.shape() != T::SHAPE);
        self.editors.push(ReflectedShapeEditor::Custom {
            shape: T::SHAPE,
            show: Box::new(move |ui, mut poke| {
                poke.get_mut::<T>().is_ok_and(|value| show(ui, value))
            }),
        });
        self
    }

    /// Render `value` inside its own two-column grid. Returns `true` if any
    /// field or enum variant changed this frame.
    pub(crate) fn show_grid<T: Facet<'static>>(
        &mut self,
        ui: &mut Ui,
        id_salt: impl AsIdSalt,
        root_label: &str,
        value: &mut T,
    ) -> bool {
        let mut changed = false;
        Grid::new(id_salt)
            .num_columns(2)
            .spacing([10.0, 6.0])
            .show(ui, |ui| {
                changed = self.show_grid_rows(ui, root_label, value);
            });
        changed
    }

    /// Render `value` as rows inside an already-open two-column [`Grid`].
    ///
    /// For structs, each non-sensitive field becomes a row. For enums, the
    /// variant selector is emitted on a row labeled `root_label`, followed by
    /// rows for the active variant's fields.
    pub(crate) fn show_grid_rows<T: Facet<'static>>(
        &mut self,
        ui: &mut Ui,
        root_label: &str,
        value: &mut T,
    ) -> bool {
        let poke = Poke::new(value);
        let root_doc = format_doc_lines(T::SHAPE.doc);
        let path_id = self.id_salt.with(root_label);
        if poke.is_struct() && self.find_editor_index(T::SHAPE).is_none() {
            if let Ok(record) = poke.into_struct() {
                return self.show_struct_rows(ui, record, path_id, 0);
            }
            return false;
        }
        self.show_value_rows(ui, poke, path_id, root_label, root_doc.as_deref(), 0)
    }

    /// Render only the variant dropdown row of enum `E` inside an already-open
    /// two-column [`Grid`], without rendering its variant payload fields.
    ///
    /// Useful when the caller needs to interleave per-stage sub-sections
    /// between a top-level enum selector and trailing fields in the same grid.
    pub(crate) fn show_enum_selector_row<E: Facet<'static>>(
        &mut self,
        ui: &mut Ui,
        label: &str,
        value: &mut E,
    ) -> bool {
        let mut poke = Poke::new(value);
        let doc = format_doc_lines(E::SHAPE.doc);
        let path_id = self.id_salt.with(label);
        self.show_enum_selector_only(ui, &mut poke, path_id, label, doc.as_deref())
    }

    fn register_enum<E: Facet<'static>>(
        mut self,
        is_visible: Option<Box<dyn Fn(usize, &'static Variant) -> bool + 'a>>,
        is_enabled: Option<Box<dyn Fn(usize, &'static Variant) -> bool + 'a>>,
        label: Option<Box<dyn Fn(usize, &'static Variant) -> String + 'a>>,
    ) -> Self {
        self.editors.retain(|editor| editor.shape() != E::SHAPE);
        self.editors.push(ReflectedShapeEditor::Enum {
            shape: E::SHAPE,
            switch_variant: switch_poke_enum_variant::<E>,
            is_visible,
            is_enabled,
            label,
        });
        self
    }

    fn find_editor_index(&self, shape: &'static Shape) -> Option<usize> {
        self.editors
            .iter()
            .position(|editor| editor.shape() == shape)
    }

    fn show_struct_rows(
        &mut self,
        ui: &mut Ui,
        mut record: PokeStruct<'_, 'static>,
        path_id: Id,
        depth: usize,
    ) -> bool {
        if depth >= 8 {
            return false;
        }
        let fields = record.ty().fields;
        let mut changed = false;
        for (index, field) in fields.iter().enumerate() {
            if field.is_sensitive() {
                ui.weak(humanize_identifier(field.effective_name()));
                ui.weak("Redacted");
                ui.end_row();
                continue;
            }
            if let Ok(field_poke) = record.field(index) {
                let field_label = humanize_identifier(field.effective_name());
                let field_doc = format_doc_lines(field.doc);
                let field_id = path_id.with((index, field.name));
                changed |= self.show_value_rows(
                    ui,
                    field_poke,
                    field_id,
                    &field_label,
                    field_doc.as_deref(),
                    depth + 1,
                );
            }
        }
        changed
    }

    fn show_value_rows(
        &mut self,
        ui: &mut Ui,
        mut poke: Poke<'_, 'static>,
        path_id: Id,
        label: &str,
        doc: Option<&str>,
        depth: usize,
    ) -> bool {
        if depth >= 8 {
            return false;
        }
        let shape = poke.shape();
        if let Some(editor_index) = self.find_editor_index(shape) {
            match &mut self.editors[editor_index] {
                ReflectedShapeEditor::Custom { show, .. } => {
                    show_field_label(ui, label, doc);
                    let changed = show(ui, poke);
                    ui.end_row();
                    return changed;
                }
                ReflectedShapeEditor::Enum { .. } => {
                    let mut changed =
                        self.show_enum_selector_only(ui, &mut poke, path_id, label, doc);
                    changed |= self.show_active_variant_rows(ui, poke, path_id, depth);
                    return changed;
                }
            }
        }

        if let Ok(text) = poke.get_mut::<String>() {
            let label_response = show_field_label(ui, label, doc);
            let width = ui.available_width().clamp(1.0, 280.0);
            let mut edit = TextEdit::singleline(text)
                .id_salt(path_id)
                .desired_width(width);
            if let Some(hint) = doc.and_then(|text| text.lines().next()) {
                edit = edit.hint_text(hint);
            }
            let changed = ui.add(edit).labelled_by(label_response.id).changed();
            ui.end_row();
            return changed;
        }

        if let Ok(flag) = poke.get_mut::<bool>() {
            let label_response = show_field_label(ui, label, doc);
            let mut response = ui.checkbox(flag, "").labelled_by(label_response.id);
            if let Some(doc) = doc {
                response = response.on_hover_text(doc);
            }
            ui.end_row();
            return response.changed();
        }

        if poke.is_option() {
            if let Ok(mut option) = poke.into_option() {
                if let Some(inner) = option.value_mut() {
                    return self.show_value_rows(ui, inner, path_id, label, doc, depth + 1);
                }
                show_field_label(ui, label, doc);
                ui.weak("None");
                ui.end_row();
            }
            return false;
        }

        if poke.is_struct() {
            if let Ok(mut record) = poke.into_struct() {
                let single_visible = matches!(record.ty().fields, [field] if !field.is_sensitive());
                if single_visible && let Ok(inner) = record.field(0) {
                    return self.show_value_rows(ui, inner, path_id, label, doc, depth + 1);
                }
                return self.show_struct_rows(ui, record, path_id, depth);
            }
            return false;
        }

        if poke.is_enum() {
            if let Ok(enumeration) = poke.into_enum()
                && let Ok(variant) = enumeration.active_variant()
            {
                show_field_label(ui, label, doc);
                let response = ui.weak(humanize_identifier(variant.effective_name()));
                if let Some(variant_doc) = format_doc_lines(variant.doc) {
                    response.on_hover_text(variant_doc);
                }
                ui.end_row();
                return self.show_active_variant_rows(ui, enumeration.into_inner(), path_id, depth);
            }
            return false;
        }

        show_field_label(ui, label, doc);
        let peek = poke.as_peek();
        if peek.shape().vtable.has_display() {
            ui.weak(peek.to_string());
        } else {
            ui.weak(peek.shape().effective_name());
        }
        ui.end_row();
        false
    }

    fn show_enum_selector_only(
        &mut self,
        ui: &mut Ui,
        poke: &mut Poke<'_, 'static>,
        path_id: Id,
        label: &str,
        doc: Option<&str>,
    ) -> bool {
        let shape = poke.shape();
        let Some(editor_index) = self.find_editor_index(shape) else {
            return false;
        };
        let ReflectedShapeEditor::Enum {
            switch_variant,
            is_visible,
            is_enabled,
            label: custom_label,
            ..
        } = &self.editors[editor_index]
        else {
            return false;
        };

        let peek = poke.as_peek();
        let Ok(peek_enum) = peek.into_enum() else {
            return false;
        };
        let Ok(active_index) = peek_enum.variant_index() else {
            return false;
        };
        let variants = peek_enum.variants();
        let Some(active_variant) = variants.get(active_index) else {
            return false;
        };

        let variant_label = |index: usize, variant: &'static Variant| -> String {
            custom_label.as_deref().map_or_else(
                || humanize_identifier(variant.effective_name()),
                |f| f(index, variant),
            )
        };

        let visible_variants: Vec<(usize, &'static Variant)> = variants
            .iter()
            .enumerate()
            .filter(|(index, variant)| {
                is_visible
                    .as_deref()
                    .is_none_or(|predicate| predicate(*index, variant))
            })
            .collect();

        let label_response = show_field_label(ui, label, doc);

        let selected_text = variant_label(active_index, active_variant);
        let active_doc = format_doc_lines(active_variant.doc);
        let mut chosen_index = active_index;

        if visible_variants.len() <= 1 {
            let response = ui.label(&selected_text).labelled_by(label_response.id);
            if let Some(tooltip) = active_doc.as_deref().or(doc) {
                response.on_hover_text(tooltip);
            }
            ui.end_row();
            return false;
        }

        let combo_response = ComboBox::from_id_salt(("reflected-enum", path_id, shape.id, label))
            .selected_text(&selected_text)
            .show_ui(ui, |ui| {
                for &(index, variant) in &visible_variants {
                    let enabled = is_enabled
                        .as_deref()
                        .is_none_or(|predicate| predicate(index, variant));
                    let option_label = variant_label(index, variant);
                    let option_doc = format_doc_lines(variant.doc);
                    ui.add_enabled_ui(enabled, |ui| {
                        let response = ui.selectable_value(&mut chosen_index, index, option_label);
                        if response.clicked() {
                            ui.close();
                        }
                        if let Some(tooltip) = option_doc {
                            response.on_hover_text(tooltip);
                        }
                    });
                }
            })
            .response
            .labelled_by(label_response.id);
        if let Some(tooltip) = active_doc.as_deref().or(doc) {
            combo_response.on_hover_text(tooltip);
        }
        ui.end_row();

        if chosen_index != active_index {
            return switch_variant(poke, chosen_index).is_ok();
        }
        false
    }

    fn show_active_variant_rows(
        &mut self,
        ui: &mut Ui,
        poke: Poke<'_, 'static>,
        path_id: Id,
        depth: usize,
    ) -> bool {
        let Ok(mut poke_enum) = poke.into_enum() else {
            return false;
        };
        let Ok(variant) = poke_enum.active_variant() else {
            return false;
        };
        let fields = variant.data.fields;
        if fields.is_empty() {
            return false;
        }
        let variant_id = path_id.with(variant.name);
        // Unwrap single-field tuple variants (such as `Permit(Draft)` or `Deny(Draft)`)
        // so the payload struct's fields align directly inside the same grid.
        if variant.data.kind == StructKind::Tuple
            && fields.len() == 1
            && let Ok(Some(inner)) = poke_enum.field(0)
        {
            let inner_shape = inner.shape();
            if inner.is_struct() && self.find_editor_index(inner_shape).is_none() {
                if let Ok(record) = inner.into_struct() {
                    return self.show_struct_rows(ui, record, variant_id, depth + 1);
                }
                return false;
            }
            let inner_label = humanize_identifier(variant.effective_name());
            let inner_doc =
                format_doc_lines(fields[0].doc).or_else(|| format_doc_lines(variant.doc));
            return self.show_value_rows(
                ui,
                inner,
                variant_id,
                &inner_label,
                inner_doc.as_deref(),
                depth + 1,
            );
        }

        let mut changed = false;
        for (index, field) in fields.iter().enumerate() {
            if field.is_sensitive() {
                ui.weak(humanize_identifier(field.effective_name()));
                ui.weak("Redacted");
                ui.end_row();
                continue;
            }
            if let Ok(Some(field_poke)) = poke_enum.field(index) {
                let field_label = field_display_label(field, index);
                let field_doc = format_doc_lines(field.doc);
                let field_id = variant_id.with((index, field.name));
                changed |= self.show_value_rows(
                    ui,
                    field_poke,
                    field_id,
                    &field_label,
                    field_doc.as_deref(),
                    depth + 1,
                );
            }
        }
        changed
    }
}

fn switch_poke_enum_variant<E: Facet<'static>>(
    poke: &mut Poke<'_, 'static>,
    variant_index: usize,
) -> Result<()> {
    let value = poke
        .get_mut::<E>()
        .map_err(|error| eyre!("accessing mutable {} via Poke: {error}", E::SHAPE))?;
    ReflectedValueEditor::switch_enum_variant(value, variant_index)
}

fn show_field_label(ui: &mut Ui, label: &str, doc: Option<&str>) -> Response {
    let response = ui.weak(label);
    if let Some(doc) = doc {
        response.on_hover_text(doc)
    } else {
        response
    }
}

fn field_display_label(field: &'static Field, index: usize) -> String {
    let name = field.effective_name();
    if name.chars().all(|ch| ch.is_ascii_digit()) {
        format!("Field {}", index + 1)
    } else {
        humanize_identifier(name)
    }
}

/// Convert a Rust/Facet identifier (`snake_case`, `kebab-case`, or `PascalCase`)
/// into sentence-cased UI text (for example, `after_running` -> `After running`,
/// `scoped-permit` -> `Scoped permit`, `PermanentRule` -> `Permanent rule`).
pub(crate) fn humanize_identifier(raw: &str) -> String {
    let mut words = Vec::new();
    let mut current = String::new();
    let chars: Vec<char> = raw.chars().collect();
    for (index, &ch) in chars.iter().enumerate() {
        if ch == '_' || ch == '-' || ch == ' ' {
            if !current.is_empty() {
                words.push(std::mem::take(&mut current));
            }
            continue;
        }
        let prev_is_lower_or_digit = index > 0
            && (chars[index - 1].is_ascii_lowercase() || chars[index - 1].is_ascii_digit());
        let next_is_lower = chars.get(index + 1).is_some_and(char::is_ascii_lowercase);
        if ch.is_ascii_uppercase()
            && !current.is_empty()
            && (prev_is_lower_or_digit || next_is_lower)
        {
            words.push(std::mem::take(&mut current));
        }
        current.push(ch);
    }
    if !current.is_empty() {
        words.push(current);
    }
    let mut result = String::new();
    for (word_index, word) in words.iter().enumerate() {
        if word_index > 0 {
            result.push(' ');
        }
        let mut chars = word.chars();
        if let Some(first) = chars.next() {
            if word_index == 0 {
                result.extend(first.to_uppercase());
            } else {
                result.extend(first.to_lowercase());
            }
            for rest in chars {
                result.extend(rest.to_lowercase());
            }
        }
    }
    result
}

fn format_doc_lines(doc: &[&str]) -> Option<String> {
    let lines: Vec<&str> = doc
        .iter()
        .map(|line| line.trim())
        .filter(|line| !line.is_empty())
        .collect();
    (!lines.is_empty()).then(|| lines.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::Context;
    use eframe::egui::Event;
    use eframe::egui::Pos2;
    use eframe::egui::RawInput;
    use eframe::egui::Rect;
    use eframe::egui::Shape as EguiShape;
    use eframe::egui::Vec2;
    use eframe::egui::accesskit::Action;
    use eframe::egui::accesskit::ActionRequest;
    use eframe::egui::accesskit::TreeId;

    #[derive(Debug, Clone, Default, PartialEq, Eq, Facet)]
    #[facet(rename_all = "kebab-case")]
    #[repr(u8)]
    enum SampleFollowUp {
        /// Let the caller keep going.
        #[default]
        ContinueTurn,
        /// Stop right away.
        StopReply,
    }

    #[derive(Debug, Clone, Default, PartialEq, Eq, Facet)]
    struct SampleDeny {
        /// What happens next.
        after_denying: SampleFollowUp,
        /// Optional deny reason…
        reason: String,
    }

    #[derive(Debug, Clone, PartialEq, Eq, Facet)]
    #[facet(rename_all = "kebab-case")]
    #[repr(u8)]
    enum SampleResponse {
        /// Allow once.
        Permit {
            /// Keep quiet?
            silent: bool,
        },
        /// Reject the request.
        Deny(SampleDeny),
    }

    fn collect_texts(shape: &EguiShape, out: &mut Vec<String>) {
        match shape {
            EguiShape::Text(text) => out.push(text.galley.text().to_owned()),
            EguiShape::Vec(shapes) => {
                for nested in shapes {
                    collect_texts(nested, out);
                }
            }
            _ => {}
        }
    }

    #[test]
    fn humanizes_snake_kebab_and_pascal_identifiers() {
        assert_eq!(humanize_identifier("after_running"), "After running");
        assert_eq!(humanize_identifier("scoped-permit"), "Scoped permit");
        assert_eq!(humanize_identifier("PermanentRule"), "Permanent rule");
        assert_eq!(humanize_identifier("continue-turn"), "Continue turn");
    }

    #[test]
    fn switches_enum_variants_via_partial_and_hides_inapplicable_fields() -> Result<()> {
        let mut response = SampleResponse::Permit { silent: true };
        let ctx = Context::default();
        ctx.enable_accesskit();

        let draw = |value: &mut SampleResponse, events| {
            let mut frame = ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(640.0, 480.0))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    ReflectedValueEditor::new()
                        .with_enum::<SampleResponse>()
                        .with_enum::<SampleFollowUp>()
                        .show_grid(ui, "sample-response", "Decision", value);
                },
            );
            frame.textures_delta.clear();
            frame
        };

        let initial = draw(&mut response, Vec::new());
        let mut texts = Vec::new();
        for clipped in &initial.shapes {
            collect_texts(&clipped.shape, &mut texts);
        }
        assert!(texts.iter().any(|text| text == "Permit"));
        assert!(texts.iter().any(|text| text == "Silent"));
        assert!(
            !texts.iter().any(|text| text == "After denying"),
            "Deny-only field must not render while Permit is active: {texts:?}"
        );

        // Open the Decision ComboBox ("Permit") and choose "Deny".
        let tree = initial.platform_output.accesskit_update.unwrap();
        let (combo_id, _) = tree
            .nodes
            .iter()
            .find(|(_, node)| node.value() == Some("Permit") || node.label() == Some("Permit"))
            .expect("Decision dropdown should have value Permit");
        let opened = draw(
            &mut response,
            vec![Event::AccessKitActionRequest(ActionRequest {
                action: Action::Click,
                target_tree: TreeId::ROOT,
                target_node: *combo_id,
                data: None,
            })],
        );
        let opened_tree = opened.platform_output.accesskit_update.unwrap();
        let (deny_id, _) = opened_tree
            .nodes
            .iter()
            .find(|(_, node)| node.label() == Some("Deny"))
            .expect("Deny option should appear in Decision dropdown");
        let _ = draw(
            &mut response,
            vec![Event::AccessKitActionRequest(ActionRequest {
                action: Action::Click,
                target_tree: TreeId::ROOT,
                target_node: *deny_id,
                data: None,
            })],
        );

        assert_eq!(
            response,
            SampleResponse::Deny(SampleDeny {
                after_denying: SampleFollowUp::ContinueTurn,
                reason: String::new(),
            })
        );

        let after_deny = draw(&mut response, Vec::new());
        texts.clear();
        for clipped in &after_deny.shapes {
            collect_texts(&clipped.shape, &mut texts);
        }
        assert!(texts.iter().any(|text| text == "After denying"));
        assert!(texts.iter().any(|text| text == "Reason"));
        assert!(
            !texts.iter().any(|text| text == "Silent"),
            "Permit-only field must not render while Deny is active: {texts:?}"
        );
        Ok(())
    }
}
