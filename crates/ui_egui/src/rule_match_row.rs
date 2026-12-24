use crate::authorization_snapshot::AuthorizationSnapshot;
use crate::background_load;
use crate::portal_tab_open::PortalTabOpen;
use crate::portal_tab_target::PortalTabTarget;
use crate::reflected_table::ReflectedTable;
use crate::reflected_table_column::ReflectedTableColumn;
use crate::response_tooltip::ResponseTooltip;
use cloud_terrastodon_shell::AgentApprovalStore;
use cloud_terrastodon_shell::AgentRuleState;
use cloud_terrastodon_shell::CommandProfileId;
use cloud_terrastodon_shell::RuleMatchPreview;
use cloud_terrastodon_shell::RulePhase;
use cloud_terrastodon_shell::RuleVerdict;
use eframe::egui::Id;
use eframe::egui::Ui;
use facet::Facet;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use teamy_cancellation::CancellationScope;

/// Searchable current-policy explanation, kept separate from the actual
/// contributions saved when the request was checked.
#[derive(Facet)]
pub(crate) struct RuleMatchRow {
    pub profile: CommandProfileId,
    pub rule: RuleMatchPreview,
    pub state: &'static str,
    pub result: &'static str,
    pub decision: &'static str,
}

impl RuleMatchRow {
    fn new(profile: CommandProfileId, rule: RuleMatchPreview) -> Self {
        let result = if rule.verdict.is_none() {
            "Unavailable"
        } else if !rule.matches() {
            "No match"
        } else if rule.state == AgentRuleState::Enabled {
            "Matches"
        } else {
            "Would match"
        };
        Self {
            profile,
            state: rule.state.label(),
            result,
            decision: rule
                .verdict
                .filter(|_| rule.matches())
                .map_or("—", RuleVerdict::label),
            rule,
        }
    }

    fn key(store: &AgentApprovalStore, snapshot: &AuthorizationSnapshot) -> Id {
        Id::new(("check-rule-matches", store.decision_log_path(), snapshot.id))
    }

    pub fn refresh(ui: &Ui, store: &AgentApprovalStore, snapshot: &AuthorizationSnapshot) {
        background_load::forget::<Vec<Self>>(ui.ctx(), Self::key(store, snapshot));
    }

    pub fn load(
        ui: &mut Ui,
        store: &AgentApprovalStore,
        snapshot: &AuthorizationSnapshot,
        scope: &CancellationScope,
    ) -> Option<Arc<Vec<Self>>> {
        let request = snapshot.request.clone()?;
        let profile = snapshot.profile.clone();
        let store = store.clone();
        let scope = scope.clone();
        match background_load::load(
            ui,
            Self::key(&store, snapshot),
            store.generation(),
            Duration::MAX,
            move |_| {
                let policy = store.load()?;
                let profile = policy.resolve_id(&profile);
                let mut rows = policy
                    .preview_rules_sync(profile, &request, &scope)?
                    .into_iter()
                    .map(|rule| Self::new(profile.clone(), rule))
                    .collect::<Vec<_>>();
                rows.sort_by_key(|row| {
                    (
                        !row.rule.matches(),
                        row.rule.state != AgentRuleState::DisabledAwaitingReview,
                    )
                });
                Ok(Arc::new(rows))
            },
        ) {
            Ok(Some(rows)) => Some(rows),
            Ok(None) => {
                ui.weak("Checking current rules…");
                None
            }
            Err(error) => {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    format!("Cannot preview the current rules · {error:#}"),
                );
                None
            }
        }
    }

    fn destination(&self) -> PortalTabTarget {
        PortalTabTarget::RuleProfile {
            profile: self.profile.clone(),
            rule: Some(self.rule.id.clone()),
        }
    }

    pub fn explain(
        ui: &mut Ui,
        rows: &[Self],
        snapshot: &AuthorizationSnapshot,
    ) -> Option<PortalTabOpen> {
        let mut open = None;
        let gate = match snapshot.phase {
            RulePhase::Admission => "execution",
            RulePhase::Disclosure => "disclosure",
        };
        let mut changed = false;
        for row in rows.iter().filter(|r| r.rule.matches()) {
            let enabled = row.rule.state == AgentRuleState::Enabled;
            let recorded_same = enabled
                && snapshot.recorded.as_ref().is_some_and(|entry| {
                    entry
                        .contributions
                        .iter()
                        .any(|c| c.id == row.rule.id && Some(c.verdict) == row.rule.verdict)
                });
            if recorded_same && row.rule.limitation.is_none() {
                continue;
            }
            changed |= enabled && !recorded_same && snapshot.recorded.is_some();
            ui.horizontal_wrapped(|ui| {
                if let Some(limitation) = &row.rule.limitation {
                    ui.colored_label(
                        ui.visuals().warn_fg_color,
                        if enabled {
                            "Incomplete permit"
                        } else {
                            row.state
                        },
                    );
                    let link = ui
                        .link(row.rule.id.as_str())
                        .tooltip_above("Open this rule to review it");
                    open = PortalTabOpen::from_navigation_response(&link, || row.destination())
                        .or(open.take());
                    if enabled {
                        ui.label(format!(
                            "permitted {gate}, but falls back to Ask ({limitation})."
                        ));
                    } else {
                        ui.label(format!(
                            "would permit {gate} if enabled, but would still fall back to Ask ({limitation})."
                        ));
                    }
                } else {
                    if enabled {
                        ui.strong("Current match");
                    } else {
                        ui.colored_label(ui.visuals().warn_fg_color, row.state);
                    }
                    let link = ui
                        .link(row.rule.id.as_str())
                        .tooltip_above("Open this rule to review it");
                    open = PortalTabOpen::from_navigation_response(&link, || row.destination())
                        .or(open.take());
                    let action = match row.rule.verdict {
                        Some(RuleVerdict::Ask) => format!("require review for {gate}"),
                        _ => format!("{} {gate}", row.decision),
                    };
                    if enabled {
                        ui.label(action);
                    } else {
                        ui.label(format!("would {action} if enabled."));
                    }
                }
            });
        }
        if changed {
            ui.weak("Current matches differ from the recorded check. Run the command again for a new decision.");
        }
        open
    }

    pub fn table(ui: &mut Ui, rows: &[Self]) -> Option<PortalTabOpen> {
        ui.weak("Current rules evaluated independently against this request. Inactive revisions have no effect.");
        let columns = [
            ReflectedTableColumn::new("Rule", "rule.id")
                .with_width(210.)
                .with_navigation(|row| {
                    Some(PortalTabOpen::Current(row.get::<Self>()?.destination()))
                }),
            ReflectedTableColumn::new("Match", "result")
                .with_width(114.)
                .groupable(),
            ReflectedTableColumn::new("Decision", "decision")
                .with_width(92.)
                .groupable(),
            ReflectedTableColumn::new("Status", "state")
                .with_width(135.)
                .groupable(),
            ReflectedTableColumn::new("Revision", "rule.revision").with_width(82.),
            ReflectedTableColumn::new("Notes", "rule.limitation").with_width(240.),
        ];
        ReflectedTable::new("rule-match-table", &columns)
            .without_selection()
            .with_result_count()
            .with_search_hint("Search rules, status and decisions")
            .show_explorable(
                ui,
                rows,
                |row| Id::new((&row.rule.id, row.rule.revision)),
                &mut HashMap::new(),
            )
    }
}
