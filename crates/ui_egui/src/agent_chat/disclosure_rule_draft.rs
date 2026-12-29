use crate::review_response_draft_editor::ReviewResponseDraftEditor as Editor;
use cloud_terrastodon_execution::AuthorizationDecisionRequest;
use cloud_terrastodon_shell::DisclosureRuleScope;
use cloud_terrastodon_shell::ShellRuleExpression;
use eframe::egui::Ui;
use eyre::Result;
use eyre::ensure;
use jiff::Timestamp;
use std::collections::BTreeMap;

/// Draft for a fixed set of requests at one pending chat revision.
#[derive(Default)]
pub(super) struct DisclosureRuleDraft {
    pub scope: Option<DisclosureRuleScope>,
    duration: String,
    exact: bool,
    selected: Vec<String>,
    arguments: BTreeMap<String, String>,
    cached: Option<(
        DisclosureRuleScope,
        bool,
        String,
        Result<ShellRuleExpression>,
    )>,
}

impl DisclosureRuleDraft {
    pub fn new(requests: &[AuthorizationDecisionRequest]) -> Result<Self> {
        let mut draft = Self::default();
        if let [request] = requests
            && !request.has_hidden_inputs()
            && let Some(result) = request.as_result_disclosure()
        {
            draft.arguments =
                ShellRuleExpression::denial_arguments(&result.to_operation_request())?;
        }
        Ok(draft)
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        requests: &[AuthorizationDecisionRequest],
        scope: DisclosureRuleScope,
        share: bool,
        reason: &str,
    ) -> Result<ShellRuleExpression> {
        let old_duration = self.duration.clone();
        let span = if share {
            Editor::show_duration_preset(ui, &mut self.duration);
            Editor::span_input(
                ui,
                "Grant timespan",
                "PT1H or empty for no expiry",
                &mut self.duration,
            )
            .map_err(|e| {
                self.cached = None;
                e
            })?
        } else {
            None
        };
        let can_match = scope == DisclosureRuleScope::OperationResults
            && requests.len() == 1
            && requests[0].canonical_arguments().is_some();
        let old_exact = self.exact;
        let old_fields = self.selected.clone();
        if can_match {
            ui.horizontal_wrapped(|ui| {
                if ui
                    .selectable_label(!self.exact && self.selected.is_empty(), "Any arguments")
                    .clicked()
                {
                    self.exact = false;
                    self.selected.clear();
                }
                if ui.selectable_label(self.exact, "Exact arguments").clicked() {
                    self.exact = true;
                    self.selected.clear();
                }
            });
            if !self.arguments.is_empty() {
                ui.collapsing("Match selected arguments", |ui| {
                    Editor::select_fields(ui, self.arguments.clone(), &mut self.selected);
                    if !self.selected.is_empty() {
                        self.exact = false;
                    }
                });
            }
        }
        let reason = if share { "" } else { reason };
        if old_duration != self.duration || old_exact != self.exact || old_fields != self.selected {
            self.cached = None;
        }
        if let Some((previous, allowed, text, expression)) = &self.cached
            && (*previous, *allowed, text.as_str()) == (scope, share, reason)
        {
            return expression
                .as_ref()
                .cloned()
                .map_err(|error| eyre::eyre!("{error:#}"));
        }
        let until = if let Some(span) = span {
            let now = Timestamp::now();
            let end = now.checked_add(span)?;
            ensure!(end > now, "Choose a positive grant duration");
            Some(end)
        } else {
            None
        };
        let fields = (can_match && (self.exact || !self.selected.is_empty()))
            .then_some(self.selected.as_slice());
        let expression =
            scope.expression_with_terms(requests, share, (!share).then_some(reason), until, fields);
        let result = expression
            .as_ref()
            .cloned()
            .map_err(|error| eyre::eyre!("{error:#}"));
        self.cached = Some((scope, share, reason.to_owned(), expression));
        result
    }
}
