use cloud_terrastodon_execution::CanonicalOperationArguments;
use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_execution::ResultDisclosureOutcomeKind;
use cloud_terrastodon_shell::RuleTarget;
use cloud_terrastodon_shell::ShellRuleExpression;
use cloud_terrastodon_shell::StructuredRule;
use cloud_terrastodon_shell::StructuredRuleAction;
use cloud_terrastodon_shell::StructuredRuleCondition;
use eframe::egui::Button;
use eframe::egui::CollapsingHeader;
use eframe::egui::ComboBox;
use eframe::egui::TextEdit;
use eframe::egui::Ui;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use eyre::eyre;
use std::mem::discriminant;

/// Independent staged editor. No edits mutate the source until explicitly
/// replacing it with a validated preview, and nothing enables a policy rule.
#[derive(Debug, Default)]
pub(super) struct StructuredRuleEditor {
    rule: Option<StructuredRule>,
    // Parallel to condition rows. Invalid intermediate JSON must remain visible
    // instead of silently reverting to the last valid typed value.
    value_text: Vec<String>,
    json: String,
    json_dirty: bool,
    preview: Option<ShellRuleExpression>,
    status: String,
}

fn action_label(action: &StructuredRuleAction) -> &'static str {
    match action {
        StructuredRuleAction::Permit => "Permit (default argument matching)",
        StructuredRuleAction::PermitAnyArguments => "Permit (any arguments)",
        StructuredRuleAction::PermitEquivalentArguments => "Permit (equivalent arguments)",
        StructuredRuleAction::Deny { .. } => "Deny",
        StructuredRuleAction::Ask => "Ask for review",
        StructuredRuleAction::Abstain => "Abstain",
    }
}

fn condition_label(condition: &StructuredRuleCondition) -> &'static str {
    match condition {
        StructuredRuleCondition::Origin(_) => "Caller origin",
        StructuredRuleCondition::Operation(_) => "Operation",
        StructuredRuleCondition::ChatId(_) => "Authenticated chat ID",
        StructuredRuleCondition::NotebookId(_) => "Authenticated notebook ID",
        StructuredRuleCondition::ReadOnly => "Read-only request",
        StructuredRuleCondition::ExactArguments(_) => "Exact canonical arguments",
        StructuredRuleCondition::ArgumentEquals { .. } => "Named argument equals",
        StructuredRuleCondition::DisclosureOutcome(_) => "Disclosure outcome",
    }
}

fn condition_options() -> [StructuredRuleCondition; 8] {
    use StructuredRuleCondition::*;
    let empty =
        || CanonicalOperationArguments::from_json_str("null").expect("valid built-in JSON null");
    [
        Origin(ExecutionOrigin::Agent),
        Operation(String::new()),
        ChatId(String::new()),
        NotebookId(String::new()),
        ReadOnly,
        ExactArguments(empty()),
        ArgumentEquals {
            name: String::new(),
            value: empty().value,
        },
        DisclosureOutcome(ResultDisclosureOutcomeKind::PrepareError),
    ]
}

fn initial_value_text(condition: &StructuredRuleCondition) -> Result<String> {
    Ok(match condition {
        StructuredRuleCondition::ExactArguments(arguments) => {
            facet_json::to_string_pretty(arguments.as_value())?
        }
        StructuredRuleCondition::ArgumentEquals { value, .. } => {
            facet_json::to_string_pretty(value)?
        }
        _ => String::new(),
    })
}

impl StructuredRuleEditor {
    fn invalidate(&mut self) {
        self.preview = None;
        self.status.clear();
    }

    fn reset(&mut self, rule: StructuredRule) -> Result<()> {
        let value_text = rule
            .conditions
            .iter()
            .map(initial_value_text)
            .collect::<Result<Vec<_>>>()?;
        let json = facet_json::to_string_pretty(&rule)?;
        *self = Self {
            rule: Some(rule),
            value_text,
            json,
            ..Self::default()
        };
        Ok(())
    }

    fn materialize(&self) -> Result<StructuredRule> {
        ensure!(
            !self.json_dirty,
            "Apply or discard pending JSON edits before generating a preview."
        );
        let mut rule = self
            .rule
            .clone()
            .ok_or_else(|| eyre!("No structured draft"))?;
        ensure!(
            rule.conditions.len() == self.value_text.len(),
            "Condition draft is out of sync"
        );
        for (index, (condition, raw)) in
            rule.conditions.iter_mut().zip(&self.value_text).enumerate()
        {
            match condition {
                StructuredRuleCondition::ExactArguments(arguments) => {
                    *arguments =
                        CanonicalOperationArguments::from_json_str(raw).wrap_err_with(|| {
                            format!("Condition {}: invalid canonical arguments JSON", index + 1)
                        })?;
                }
                StructuredRuleCondition::ArgumentEquals { value, .. } => {
                    *value = facet_json::from_str(raw).map_err(|error| {
                        eyre!(
                            "Condition {}: invalid argument value JSON: {error}",
                            index + 1
                        )
                    })?;
                }
                _ => {}
            }
        }
        Ok(rule)
    }

    fn refresh_json(&mut self) {
        if let Ok(rule) = self.materialize()
            && let Ok(json) = facet_json::to_string_pretty(&rule)
        {
            self.json = json;
        }
    }

    fn preview(&mut self) {
        self.invalidate();
        match self.materialize().and_then(|rule| rule.to_expression()) {
            Ok(source) => self.preview = Some(source),
            Err(error) => self.status = format!("{error:#}"),
        }
    }

    fn import_json(&mut self) {
        self.invalidate();
        match StructuredRule::from_json(&self.json).and_then(|rule| {
            // Refuse a JSON import that drops unknown fields (including nested
            // variant fields). Compare structurally, not by textual formatting.
            let original = CanonicalOperationArguments::from_json_str(&self.json)?;
            let canonical =
                CanonicalOperationArguments::from_json_str(&facet_json::to_string(&rule)?)?;
            ensure!(
                original == canonical,
                "JSON contains unknown or noncanonical fields; no fields were dropped"
            );
            self.reset(rule)
        }) {
            Ok(()) => self.status = "Structured form updated from JSON.".into(),
            Err(error) => self.status = format!("{error:#}"),
        }
    }

    fn move_condition(&mut self, from: usize, to: usize) {
        if let Some(rule) = &mut self.rule
            && from < rule.conditions.len()
            && to < rule.conditions.len()
        {
            rule.conditions.swap(from, to);
            self.value_text.swap(from, to);
            self.invalidate();
            self.refresh_json();
        }
    }

    fn remove_condition(&mut self, index: usize) {
        if let Some(rule) = &mut self.rule
            && index < rule.conditions.len()
        {
            rule.conditions.remove(index);
            self.value_text.remove(index);
            self.invalidate();
            self.refresh_json();
        }
    }

    fn read_source(&mut self, source: &str) {
        // Invalidate the prior form so an unrepresentable source cannot
        // accidentally be replaced with the previous form's rule.
        *self = Self::default();
        match source.parse::<ShellRuleExpression>() {
            Ok(source) => match StructuredRule::from_expression(&source) {
                Some(rule) => match self.reset(rule) {
                    Ok(()) => self.status = "Recognized lossless subset.".into(),
                    Err(error) => self.status = error.to_string(),
                },
                None => {
                    self.status = "Source-only rule: the original text has not been changed.".into()
                }
            },
            Err(error) => self.status = format!("Invalid source: {error}"),
        }
    }

    /// This function edits the model, not the rule's authoritative source.
    fn show_form(&mut self, ui: &mut Ui) {
        let Some(rule) = self.rule.as_mut() else {
            return;
        };
        let mut changed = false;
        ui.horizontal_wrapped(|ui| {
            ui.label("Authorization boundary");
            ComboBox::from_id_salt("structured-boundary")
                .selected_text(rule.target.label())
                .show_ui(ui, |ui| {
                    for boundary in [RuleTarget::Execute, RuleTarget::Disclose] {
                        changed |= ui
                            .selectable_value(&mut rule.target, boundary, boundary.label())
                            .changed();
                    }
                });
        });
        ui.horizontal_wrapped(|ui| {
            use StructuredRuleAction::*;
            ui.label("Action");
            ComboBox::from_id_salt("structured-action")
                .selected_text(action_label(&rule.action))
                .show_ui(ui, |ui| {
                    for action in [
                        Abstain,
                        Ask,
                        Deny {
                            reason: String::new(),
                        },
                        Permit,
                        PermitAnyArguments,
                        PermitEquivalentArguments,
                    ] {
                        let selected = discriminant(&rule.action) == discriminant(&action);
                        if ui
                            .selectable_label(selected, action_label(&action))
                            .clicked()
                            && !selected
                        {
                            rule.action = action;
                            changed = true;
                        }
                    }
                });
            if let Deny { reason } = &mut rule.action {
                ui.label("Reason");
                changed |= ui
                    .add(TextEdit::singleline(reason).hint_text("Explain the denial"))
                    .changed();
            }
        });
        ui.separator();
        ui.strong("Conditions · all must match, in this order");
        if rule.conditions.is_empty() {
            ui.weak("No conditions: matches every request at the selected boundary.");
        }
        let len = rule.conditions.len();
        let mut move_row = None;
        let mut remove_row = None;
        for index in 0..len {
            let condition = &mut rule.conditions[index];
            let raw = &mut self.value_text[index];
            ui.push_id(index, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(format!("{}.", index + 1));
                    ComboBox::from_id_salt("condition-kind")
                        .selected_text(condition_label(condition))
                        .show_ui(ui, |ui| {
                            for option in condition_options() {
                                let selected = discriminant(condition) == discriminant(&option);
                                if ui
                                    .selectable_label(selected, condition_label(&option))
                                    .clicked()
                                    && !selected
                                {
                                    *condition = option;
                                    // A changed JSON value starts blank and must
                                    // be filled, not silently initialized as null.
                                    raw.clear();
                                    changed = true;
                                }
                            }
                        });
                    if ui
                        .add_enabled(index > 0, Button::new("↑"))
                        .on_hover_text("Move condition earlier")
                        .clicked()
                    {
                        move_row = Some((index, index - 1));
                    }
                    if ui
                        .add_enabled(index + 1 < len, Button::new("↓"))
                        .on_hover_text("Move condition later")
                        .clicked()
                    {
                        move_row = Some((index, index + 1));
                    }
                    if ui.small_button("Remove").clicked() {
                        remove_row = Some(index);
                    }
                });
                ui.indent("condition-value", |ui| {
                    use StructuredRuleCondition::*;
                    match condition {
                        Origin(origin) => {
                            ComboBox::from_id_salt("origin")
                                .selected_text(origin.label())
                                .show_ui(ui, |ui| {
                                    for value in [ExecutionOrigin::Agent, ExecutionOrigin::User] {
                                        changed |= ui
                                            .selectable_value(origin, value, value.label())
                                            .changed();
                                    }
                                });
                        }
                        Operation(operation) => {
                            changed |= ui
                                .add(
                                    TextEdit::singleline(operation)
                                        .hint_text("Canonical operation name")
                                        .desired_width(f32::INFINITY),
                                )
                                .changed();
                        }
                        ChatId(id) => {
                            changed |= ui
                                .add(
                                    TextEdit::singleline(id)
                                        .hint_text("Exact authenticated chat ID")
                                        .desired_width(f32::INFINITY),
                                )
                                .changed();
                        }
                        NotebookId(id) => {
                            changed |= ui
                                .add(
                                    TextEdit::singleline(id)
                                        .hint_text("Exact authenticated notebook ID")
                                        .desired_width(f32::INFINITY),
                                )
                                .changed();
                        }
                        ReadOnly => {
                            ui.weak("The request must have a known read-only effect tree.");
                        }
                        ExactArguments(_) => {
                            ui.label("Canonical arguments JSON value");
                            changed |= ui
                                .add(
                                    TextEdit::multiline(raw)
                                        .code_editor()
                                        .desired_rows(2)
                                        .desired_width(f32::INFINITY),
                                )
                                .changed();
                            if let Err(error) = CanonicalOperationArguments::from_json_str(raw) {
                                ui.colored_label(
                                    ui.visuals().error_fg_color,
                                    format!("Invalid JSON: {error}"),
                                );
                            }
                        }
                        ArgumentEquals { name, .. } => {
                            ui.label("Canonical field name");
                            changed |= ui
                                .add(TextEdit::singleline(name).hint_text("Field name"))
                                .changed();
                            ui.label("Expected JSON value");
                            changed |= ui
                                .add(
                                    TextEdit::multiline(raw)
                                        .code_editor()
                                        .desired_rows(2)
                                        .desired_width(f32::INFINITY),
                                )
                                .changed();
                            if let Err(error) = CanonicalOperationArguments::from_json_str(raw) {
                                ui.colored_label(
                                    ui.visuals().error_fg_color,
                                    format!("Invalid JSON: {error}"),
                                );
                            }
                        }
                        DisclosureOutcome(outcome) => {
                            ComboBox::from_id_salt("disclosure-outcome")
                                .selected_text(outcome.label())
                                .show_ui(ui, |ui| {
                                    for value in [
                                        ResultDisclosureOutcomeKind::Output,
                                        ResultDisclosureOutcomeKind::ExecutionError,
                                        ResultDisclosureOutcomeKind::PolicyDenied,
                                        ResultDisclosureOutcomeKind::PrepareError,
                                    ] {
                                        changed |= ui
                                            .selectable_value(outcome, value, value.label())
                                            .changed();
                                    }
                                });
                        }
                    }
                });
                ui.separator();
            });
        }
        if ui
            .add_enabled(len < 16, Button::new("Add condition"))
            .clicked()
        {
            rule.conditions.push(StructuredRuleCondition::ReadOnly);
            self.value_text.push(String::new());
            changed = true;
        }
        // Structural edits are applied after rows have been drawn.
        if let Some(index) = remove_row {
            self.remove_condition(index);
        } else if let Some((from, to)) = move_row {
            self.move_condition(from, to);
        }
        if changed {
            self.invalidate();
            self.refresh_json();
        }
    }

    pub(super) fn show(&mut self, ui: &mut Ui, source: &mut String) {
        CollapsingHeader::new("Structured rule (stateless)")
            .id_salt("structured-rule-editor")
            .show(ui, |ui| {
                ui.weak("Match conditions are not reusable grants. Expiry and use limits belong to persisted grants; the raw source stays authoritative.");
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Read source as structured").clicked() {
                        self.read_source(source);
                    }
                    if ui.button("Start new structured draft").clicked() {
                        if let Err(error) = self.reset(StructuredRule::default()) {
                            self.status = error.to_string();
                        }
                    }
                });
                if self.rule.is_some() {
                    ui.add_enabled_ui(!self.json_dirty, |ui| self.show_form(ui));
                    CollapsingHeader::new("Structured JSON")
                        .id_salt("structured-json")
                        .show(ui, |ui| {
                            if self.materialize().is_err() && !self.json_dirty {
                                ui.weak("JSON shown is the last valid form. Fix the highlighted value before generating source.");
                            }
                            if ui.add(TextEdit::multiline(&mut self.json).code_editor().desired_rows(5).desired_width(f32::INFINITY)).changed() {
                                self.json_dirty = true;
                                self.invalidate();
                            }
                            if self.json_dirty {
                                ui.weak("JSON draft is not yet synchronized with the form.");
                                ui.horizontal_wrapped(|ui| {
                                    if ui.button("Apply JSON to form").clicked() { self.import_json(); }
                                    if ui.button("Discard JSON edits").clicked() {
                                        self.json_dirty = false;
                                        self.invalidate();
                                        self.refresh_json();
                                    }
                                });
                            }
                        });
                    if ui.add_enabled(!self.json_dirty, Button::new("Generate validated source preview")).clicked() {
                        self.preview();
                    }
                }
                if !self.status.is_empty() { ui.label(&self.status); }
                if let Some(preview) = &self.preview {
                    ui.add(eframe::egui::Label::new(preview.as_str()).selectable(true));
                    if ui.button("Replace source editor with preview").clicked() {
                        *source = preview.as_str().to_owned();
                        self.status = "Source replaced; save a proposal and review separately.".into();
                    }
                }
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::Context;
    use eframe::egui::RawInput;

    #[test]
    fn default_and_headless_form_render_without_touching_source() -> Result<()> {
        let mut editor = StructuredRuleEditor::default();
        editor.reset(StructuredRule::default())?;
        let mut source = "permit".to_owned();
        let ctx = Context::default();
        let mut frame = ctx.run_ui(RawInput::default(), |ui| {
            editor.show_form(ui);
        });
        frame.textures_delta.clear();
        assert!(!frame.shapes.is_empty());
        editor.preview();
        assert!(editor.preview.is_some());
        assert_eq!(editor.materialize()?.action, StructuredRuleAction::Abstain);
        let mut frame = ctx.run_ui(RawInput::default(), |ui| editor.show(ui, &mut source));
        frame.textures_delta.clear();
        assert!(!frame.shapes.is_empty());
        assert_eq!(source, "permit");
        Ok(())
    }

    #[test]
    fn incomplete_value_and_json_drafts_invalidate_preview() -> Result<()> {
        let mut editor = StructuredRuleEditor::default();
        editor.reset(StructuredRule {
            target: RuleTarget::Execute,
            conditions: vec![
                StructuredRuleCondition::ArgumentEquals {
                    name: "name".into(),
                    value: CanonicalOperationArguments::from_json_str(r#""example""#)?.value,
                },
                StructuredRuleCondition::ReadOnly,
            ],
            action: StructuredRuleAction::Ask,
        })?;
        editor.preview();
        assert!(editor.preview.is_some());
        editor.value_text[0] = "{".into();
        editor.invalidate();
        editor.preview();
        assert!(editor.preview.is_none());
        editor.move_condition(0, 1);
        assert_eq!(editor.value_text[1], "{");
        editor.remove_condition(1);
        editor.preview();
        assert!(editor.preview.is_some());
        editor.json_dirty = true;
        editor.json = "{".into();
        editor.invalidate();
        editor.preview();
        assert!(editor.preview.is_none());
        editor.import_json();
        assert!(editor.json_dirty);
        assert!(editor.materialize().is_err());
        Ok(())
    }

    #[test]
    fn source_only_resets_stale_structured_preview() -> Result<()> {
        let mut editor = StructuredRuleEditor::default();
        editor.reset(StructuredRule::default())?;
        editor.preview();
        assert!(editor.preview.is_some());
        editor.read_source("permit");
        assert!(editor.rule.is_none());
        assert!(editor.preview.is_none());
        assert!(editor.status.contains("Source-only"));
        Ok(())
    }
}
