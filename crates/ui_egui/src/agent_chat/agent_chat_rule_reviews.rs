use super::agent_chat_shell_rule_draft::AgentChatShellRuleDraft;
use super::agent_chat_shell_rule_draft::ShellRuleProposal;
use super::agent_chat_state::AgentChat;
use super::rule_highlight::rule_highlight;
use super::rule_profiles::ready;
use super::shell_rule_template_draft::ShellRuleTemplateDraft;
use crate::inventory_table::show_inventory_table;
use crate::portal_tab_open::PortalTabOpen;
use crate::portal_tab_target::PortalTabTarget;
use crate::registry_view::request_inspector;
use crate::response_tooltip::ResponseTooltip;
use cloud_terrastodon_shell::AgentRuleDefinition;
use cloud_terrastodon_shell::AgentRuleId;
use cloud_terrastodon_shell::AgentRuleRecord;
use cloud_terrastodon_shell::AgentRuleRevision;
use cloud_terrastodon_shell::AgentRuleState;
use cloud_terrastodon_shell::CommandProfileId;
use cloud_terrastodon_shell::RuleTarget;
use cloud_terrastodon_shell::SafetyRuleReviewDecision;
use cloud_terrastodon_shell::SafetyRuleTemplate;
use cloud_terrastodon_shell::ShellRuleExpression;
use eframe::egui::Button;
use eframe::egui::CollapsingHeader;
use eframe::egui::ComboBox;
use eframe::egui::Label;
use eframe::egui::RichText;
use eframe::egui::ScrollArea;
use eframe::egui::TextEdit;
use eframe::egui::Ui;
use egui_extras::Column;
use teamy_tracing::gui::escape_display;

pub(super) fn show_rules(
    ui: &mut Ui,
    chat: &mut AgentChat,
    profile: &CommandProfileId,
    rule: Option<&AgentRuleId>,
) -> Option<PortalTabOpen> {
    if !ready(ui, chat) {
        return None;
    }
    let policy = chat.rules.as_ref()?;
    let records = match policy.profile_records(profile) {
        Ok(records) => records,
        Err(error) => {
            ui.colored_label(ui.visuals().error_fg_color, format!("{error:#}"));
            return None;
        }
    };
    let mut open = None;
    let selected = if let Some(id) = rule {
        let Some(record) = records.iter().find(|r| r.id == *id) else {
            ui.weak("This rule is no longer in the profile.");
            return None;
        };
        Some(record)
    } else {
        None
    };
    let action = if let Some(record) = selected {
        let choice = ui
            .horizontal_wrapped(|ui| {
                let mut choice = actions(ui, record);
                if record.previous.is_some()
                    && !record.mandatory()
                    && ui
                        .small_button("Disable active revision")
                        .tooltip_above(
                            "Stop enforcing the previous revision and keep the proposal disabled",
                        )
                        .clicked()
                {
                    choice = Some(SafetyRuleReviewDecision::KeepDisabled);
                }
                choice
            })
            .inner;
        ui.separator();
        if record.current.state == AgentRuleState::DisabledAwaitingReview {
            ui.colored_label(ui.visuals().warn_fg_color, if record.previous.is_some() {
                "Awaiting review. The previous revision stays active until you apply this update."
            } else {
                "Awaiting review. This proposal has no effect until you enable it."
            });
        }
        show_revision(ui, &record.current);
        ui.push_id("saved-request", |ui| request_inspector(ui, &mut open));
        if let Some(previous) = &record.previous {
            ui.separator();
            ui.strong("Still in force until the proposal is reviewed");
            show_revision(ui, previous);
        }
        choice.map(|decision| (record, decision))
    } else {
        ui.heading("Rules");
        ui.label(
            "Execution and sharing are independent. Each defaults to Ask. Denials take precedence.",
        );
        let pending = records
            .iter()
            .filter(|record| record.current.state == AgentRuleState::DisabledAwaitingReview)
            .count();
        if pending > 0 {
            ui.colored_label(ui.visuals().warn_fg_color,
                format!("Awaiting review ({pending}). New proposals are inactive. Open a rule to review and enable it."));
        }
        show_rule_reviews(ui, profile, records, &mut open)
    };
    if let Some((record, decision)) = action {
        let id = record.id.clone();
        let revision = record.current.revision;
        let profile = profile.clone();
        if decision == SafetyRuleReviewDecision::Delete && rule.is_some() {
            open = Some(PortalTabOpen::Current(PortalTabTarget::RuleProfile {
                profile: profile.clone(),
                rule: None,
            }));
        }
        chat.update_rules(ui, move |store| {
            if decision == SafetyRuleReviewDecision::Delete {
                store.delete_profile_rule(&profile, &id, revision)?;
                return store.load();
            }
            store.review_profile_rule(
                &profile,
                &id,
                revision,
                decision == SafetyRuleReviewDecision::Enable,
            )
        });
        return open;
    }
    if selected.is_none_or(|record| {
        !matches!(
            record.current.definition,
            AgentRuleDefinition::BuiltInShell { .. }
        )
    }) {
        let key = (profile.clone(), rule.cloned());
        let notice = ui.make_persistent_id(("saved-proposal", &key));
        if let Some((id, revision)) = ui.data(|data| data.get_temp::<(AgentRuleId, u32)>(notice)) {
            if records.iter().any(|r| {
                r.id == id
                    && r.current.revision == revision
                    && r.current.state == AgentRuleState::DisabledAwaitingReview
            }) {
                ui.horizontal_wrapped(|ui| {
                    ui.colored_label(ui.visuals().warn_fg_color, "Saved · Awaiting review");
                    let response = ui
                        .link(format!("Review {id}"))
                        .tooltip_above("Open the proposal to review and enable it");
                    open = PortalTabOpen::from_navigation_response(&response, || {
                        PortalTabTarget::RuleProfile {
                            profile: profile.clone(),
                            rule: Some(id),
                        }
                    })
                    .or(open.take());
                });
            } else {
                ui.data_mut(|data| data.remove::<(AgentRuleId, u32)>(notice));
            }
        }
        let draft = chat
            .shell_rule_drafts
            .entry(key.clone())
            .or_insert_with(|| {
                selected
                    .map(AgentChatShellRuleDraft::for_revision)
                    .unwrap_or_default()
            });
        if let Some((id, expression, description)) =
            show_shell_rule_authoring(ui, draft, selected, &mut open)
        {
            let target = draft.target;
            let source = draft.expression.clone();
            let profile = profile.clone();
            let ctx = ui.ctx().clone();
            chat.saving_shell_rule = Some(key);
            chat.update_rules(ui, move |store| {
                verify_proposal_source(&source, &expression)?;
                let saved =
                    store.propose_rule(&profile, id.as_ref(), target, expression, description)?;
                let policy = store.load()?;
                if saved.current.state == AgentRuleState::DisabledAwaitingReview {
                    ctx.data_mut(|data| {
                        data.insert_temp(notice, (saved.id, saved.current.revision))
                    });
                }
                Ok(policy)
            });
        }
    }
    open
}

/// The source may contain a directory link that changed after the preview.
/// Re-resolve it in the save job before persisting the reviewed expression.
fn verify_proposal_source(source: &str, preview: &ShellRuleExpression) -> eyre::Result<()> {
    let current: ShellRuleExpression = source.parse()?;
    eyre::ensure!(
        &current == preview,
        "A read directory changed since validation. Reload approvals and review the rule again."
    );
    Ok(())
}

fn state(revision: &AgentRuleRevision) -> &'static str {
    if revision.diagnostic.is_some() {
        return "Needs attention";
    }
    revision.state.label()
}

fn show_revision(ui: &mut Ui, revision: &AgentRuleRevision) {
    ui.horizontal_wrapped(|ui| {
        ui.strong(state(revision));
        ui.separator();
        ui.label(revision.definition.target().label());
        ui.separator();
        ui.weak(format!("Revision {}", revision.revision));
    });
    let summary = revision.definition.summary();
    if !summary.is_empty() {
        ui.label(escape_display(&summary));
    }
    if let Some(error) = &revision.diagnostic {
        ui.colored_label(ui.visuals().error_fg_color, escape_display(error));
    }
    if let Some(expression) = revision.definition.shell_expression() {
        ui.horizontal(|ui| {
            ui.strong("Rule definition");
            if ui.small_button("Copy").clicked() {
                ui.ctx().copy_text(expression.diagnostic_definition());
            }
        });
        ScrollArea::horizontal()
            .id_salt(("expression", revision.revision))
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.add(
                    Label::new(rule_highlight(ui, &expression.diagnostic_definition()))
                        .extend()
                        .selectable(true),
                );
            });
    }
}

fn actions(ui: &mut Ui, record: &AgentRuleRecord) -> Option<SafetyRuleReviewDecision> {
    use SafetyRuleReviewDecision::Delete;
    use SafetyRuleReviewDecision::Enable;
    use SafetyRuleReviewDecision::KeepDisabled;
    if record.mandatory() {
        ui.weak("Built in")
            .tooltip_above("Always enforced in this profile");
        return None;
    }
    let current = &record.current;
    // Only the displayed revision can be enabled or disabled here. When a
    // replacement is pending, its predecessor has its own control in details.
    let change = match current.state {
        AgentRuleState::Enabled => Some((KeepDisabled, "Disable")),
        AgentRuleState::Disabled | AgentRuleState::DisabledAwaitingReview => {
            current.diagnostic.is_none().then_some((
                Enable,
                if record.previous.is_some() {
                    "Apply update"
                } else {
                    "Enable"
                },
            ))
        }
    };
    if let Some((decision, label)) = change
        && ui.small_button(label).clicked()
    {
        return Some(decision);
    }
    if record.can_delete() && ui.small_button("Delete").clicked() {
        return Some(Delete);
    }
    None
}

fn show_rule_reviews<'a>(
    ui: &mut Ui,
    profile: &CommandProfileId,
    records: &'a [AgentRuleRecord],
    open: &mut Option<PortalTabOpen>,
) -> Option<(&'a AgentRuleRecord, SafetyRuleReviewDecision)> {
    let mut ordered: Vec<_> = records.iter().collect();
    ordered.sort_by_key(|record| {
        (
            record.current.state != AgentRuleState::DisabledAwaitingReview,
            record.mandatory(),
            record.id.as_str(),
        )
    });
    let wide = ui.available_width() > 740.;
    let compact = ui.available_width() < 540.;
    let mut decision = None;
    show_inventory_table(ui, |table| {
        let mut table = table
            .id_salt(("agent-rule-reviews", wide, compact))
            .column(if wide {
                Column::initial(252.).at_least(120.).clip(true)
            } else {
                Column::remainder().at_least(90.).clip(true)
            })
            .column(Column::initial(124.).at_least(72.).clip(true));
        if !compact {
            table = table.column(Column::initial(142.).clip(true));
        }
        if wide {
            table = table.column(Column::remainder().at_least(84.).clip(true));
        }
        if !compact {
            table = table.column(Column::initial(188.).at_least(160.).clip(true));
        }
        table
            .max_scroll_height(310.)
            .header(28., |mut header| {
                header.col(|ui| {
                    ui.strong("Rule ID");
                });
                header.col(|ui| {
                    ui.strong("Status");
                });
                if !compact {
                    header.col(|ui| {
                        ui.strong("Applies to");
                    });
                }
                if wide {
                    header.col(|ui| {
                        ui.strong("Description");
                    });
                }
                if !compact {
                    header.col(|ui| {
                        ui.strong("Actions");
                    });
                }
            })
            .body(|body| {
                body.rows(29., ordered.len(), |mut row| {
                    let record = ordered[row.index()];
                    let current = &record.current;
                    row.col(|ui| {
                        let response = ui.link(record.id.as_str()).tooltip_above(format!(
                            "{} · {}\n{}",
                            record.id,
                            current.definition.target().label(),
                            escape_display(&current.definition.summary())
                        ));
                        if let Some(link) =
                            PortalTabOpen::from_navigation_response(&response, || {
                                PortalTabTarget::RuleProfile {
                                    profile: profile.clone(),
                                    rule: Some(record.id.clone()),
                                }
                            })
                        {
                            *open = Some(link);
                        }
                    });
                    row.col(|ui| {
                        let status = if record.previous.is_some() {
                            "Update pending"
                        } else {
                            state(current)
                        };
                        let status = if current.state == AgentRuleState::DisabledAwaitingReview {
                            RichText::new(status)
                                .color(ui.visuals().warn_fg_color)
                                .strong()
                        } else {
                            RichText::new(status)
                        };
                        ui.add(Label::new(status).truncate())
                            .tooltip_above(format!("Revision {}", current.revision));
                    });
                    if !compact {
                        row.col(|ui| {
                            ui.add(Label::new(current.definition.target().label()).truncate());
                        });
                    }
                    if wide {
                        row.col(|ui| {
                            let description = escape_display(&current.definition.summary());
                            ui.add(Label::new(&description).truncate())
                                .tooltip_above(description);
                        });
                    }
                    if !compact {
                        row.col(|ui| {
                            if let Some(choice) = actions(ui, record) {
                                decision = Some((record, choice));
                            }
                        });
                    }
                })
            });
    });
    decision
}

fn template_builder(ui: &mut Ui, draft: &mut AgentChatShellRuleDraft) {
    ui.collapsing("Use a template", |ui| {
        let builder = &mut draft.builder;
        ComboBox::from_id_salt("rule-template")
            .selected_text(builder.template.label())
            .show_ui(ui, |ui| {
                for template in SafetyRuleTemplate::ALL {
                    ui.selectable_value(&mut builder.template, template, template.label());
                }
            });
        if builder.template != SafetyRuleTemplate::HumanReads {
            ui.horizontal_wrapped(|ui| {
                ui.label("Account");
                ui.add(
                    TextEdit::singleline(&mut builder.account)
                        .desired_width(172.)
                        .hint_text("Alias or ID"),
                );
                ui.label("Tenant");
                ui.add(
                    TextEdit::singleline(&mut builder.tenant)
                        .desired_width(172.)
                        .hint_text("Alias or ID"),
                );
            });
            ui.weak("Other identities get no decision from this rule. IDs stay valid across alias changes.");
            if builder.account.trim().is_empty() || builder.tenant.trim().is_empty() {
                ui.weak("Enter both an account and a tenant to generate the rule.");
                return;
            }
        }
        let source = draft.template_check.poll(ui.ctx(), builder, ShellRuleTemplateDraft::expression);
        if let Some(Err(error)) = &source {
            ui.colored_label(ui.visuals().error_fg_color, escape_display(error));
            return;
        }
        let button = if draft.expression.is_empty() {
            "Insert expression"
        } else {
            "Replace expression"
        };
        ui.horizontal(|ui| {
            let insert = ui.add_enabled(source.is_some(), Button::new(button));
            if let Some(Ok(source)) = source {
                if insert.clicked() {
                    draft.expression = source.diagnostic_definition();
                    if draft.description.is_empty() {
                        draft.description = builder.template.label().into();
                    }
                }
            } else {
                ui.weak("Checking template…");
            }
        });
    });
}

fn show_shell_rule_authoring(
    ui: &mut Ui,
    draft: &mut AgentChatShellRuleDraft,
    existing: Option<&AgentRuleRecord>,
    open: &mut Option<PortalTabOpen>,
) -> Option<ShellRuleProposal> {
    let mut submitted = None;
    let title = if existing.is_some() {
        "Edit as new revision"
    } else {
        "Add shell rule"
    };
    CollapsingHeader::new(title)
        .id_salt("agent-chat-add-shell-rule")
        .default_open(false)
        .show(ui, |ui| {
            template_builder(ui, draft);
            ui.horizontal_wrapped(|ui| {
                ui.label("Applies to");
                for target in RuleTarget::ALL {
                    ui.selectable_value(&mut draft.target, target, target.label());
                }
            });
            ui.add_enabled_ui(existing.is_none(), |ui| {
                ui.horizontal(|ui| {
                    ui.label("Rule ID");
                    ui.add(
                        TextEdit::singleline(&mut draft.id)
                            .hint_text("optional (for example, allow-personal-rg)")
                            .desired_width(240.0),
                    );
                });
            });
            ui.horizontal(|ui| {
                ui.label("Description");
                ui.add(
                    TextEdit::singleline(&mut draft.description)
                        .hint_text("optional human-readable summary")
                        .desired_width(360.0),
                );
            });
            ui.push_id("draft-request", |ui| request_inspector(ui, open));
            ui.label("Shell rule expression");
            ui.add(
                TextEdit::multiline(&mut draft.expression)
                    .code_editor()
                    .layouter(&mut |ui, text, width| {
                        let mut job = rule_highlight(ui, text.as_str());
                        job.wrap.max_width = width;
                        ui.painter().layout_job(job)
                    })
                    .desired_rows(5)
                    .desired_width(f32::INFINITY)
                    .hint_text(
                        r#"if { $request.operation | is '"..."' } { permit --timeout 30s --equivalent-args }"#,
                    ),
            );
            let validation = draft.validate(ui.ctx());
            if let Some(Err(error)) = &validation {
                ui.colored_label(
                    ui.visuals().error_fg_color,
                    escape_display(&format!("Static validation failed: {error}")),
                );
            }
            let can_save = matches!(validation, Some(Ok(_)));
            let failed = matches!(validation, Some(Err(_)));
            let checking = validation.is_none() && !draft.expression.trim().is_empty();
            ui.weak("Saving creates a proposal. Review and enable it to change permissions.");
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(can_save, Button::new("Save rule proposal"))
                    .clicked()
                    && let Some(Ok(valid)) = validation
                {
                    submitted = Some(valid);
                }
                if (!draft.id.is_empty()
                    || !draft.description.is_empty()
                    || !draft.expression.is_empty())
                    && ui.button(if existing.is_some() { "Reset" } else { "Clear" }).clicked()
                {
                    if let Some(record) = existing {
                        *draft = AgentChatShellRuleDraft::for_revision(record);
                    } else {
                        draft.clear();
                    }
                } else if checking {
                    ui.weak("Checking rule…");
                } else if failed && ui.small_button("Check again").clicked() {
                    draft.expression_check = Default::default();
                    ui.ctx().request_repaint();
                }
            });
        });
    submitted
}

#[cfg(test)]
mod tests {
    use super::*;
    use cloud_terrastodon_shell::AgentApprovalStore;
    use eframe::egui::Context;
    use eframe::egui::Event;
    use eframe::egui::Modifiers;
    use eframe::egui::PointerButton;
    use eframe::egui::Pos2;
    use eframe::egui::RawInput;
    use eframe::egui::Rect;
    use eframe::egui::Shape;
    use eframe::egui::Vec2;

    #[tokio::test]
    async fn expanded_rule_editor_reuses_unchanged_inputs() {
        use super::super::shell_rule_check::STARTS;
        use super::super::shell_rule_check::ShellRuleCheck;
        use std::time::Duration;
        use std::time::Instant;

        let ctx = Context::default();
        ctx.global_style_mut(|style| style.animation_time = 0.);
        let mut draft = AgentChatShellRuleDraft::default();
        let frame = |draft: &mut AgentChatShellRuleDraft, events| {
            let mut output = ctx.run_ui(
                RawInput {
                    events,
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1200., 1400.))),
                    ..Default::default()
                },
                |ui| {
                    show_shell_rule_authoring(ui, draft, None, &mut None);
                },
            );
            output.textures_delta.clear();
            output
        };
        let click = |draft: &mut AgentChatShellRuleDraft, label: &str| {
            let pos = frame(draft, vec![])
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    Shape::Text(t) if t.galley.text() == label => {
                        Some(t.visual_bounding_rect().center())
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("missing {label}"));
            for pressed in [true, false] {
                frame(
                    draft,
                    vec![
                        Event::PointerMoved(pos),
                        Event::PointerButton {
                            pos,
                            pressed,
                            button: PointerButton::Primary,
                            modifiers: Modifiers::NONE,
                        },
                    ],
                );
            }
        };
        let idle = async |draft: &mut AgentChatShellRuleDraft, label: &str| {
            tokio::time::timeout(Duration::from_secs(5), async {
                loop {
                    frame(draft, vec![]);
                    if !matches!(draft.template_check, ShellRuleCheck::Checking { .. })
                        && !matches!(draft.expression_check, ShellRuleCheck::Checking { .. })
                    {
                        break;
                    }
                    tokio::task::yield_now().await;
                }
            })
            .await
            .expect("editor checks should settle");
            let previous = STARTS.get();
            let start = Instant::now();
            for _ in 0..8 {
                frame(draft, vec![]);
            }
            let work = STARTS.get() - previous;
            eprintln!(
                "rule editor {label} {:?} per frame, {work} new checks",
                start.elapsed() / 8
            );
            assert_eq!(work, 0, "{label} should be idle");
        };

        idle(&mut draft, "closed").await;
        click(&mut draft, "Add shell rule");
        idle(&mut draft, "empty").await;
        click(&mut draft, "Use a template");
        idle(&mut draft, "human reads template").await;
        click(&mut draft, "Insert expression");
        assert!(draft.expression.contains("$request.read_only()"));
        idle(&mut draft, "template and inserted expression").await;
        click(&mut draft, "Use a template");
        idle(&mut draft, "expression only").await;
        assert!(matches!(draft.validate(&ctx), Some(Ok(_))));
        draft.expression = "if {".into();
        idle(&mut draft, "unfinished").await;
        assert!(matches!(draft.validate(&ctx), Some(Err(_))));
        draft.expression.clear();
        click(&mut draft, "$request shape");
        idle(&mut draft, "request shape").await;
        click(&mut draft, "$request shape");

        draft.builder = ShellRuleTemplateDraft {
            template: SafetyRuleTemplate::PermitAccount,
            account: "sample".into(),
            tenant: "synthetic".into(),
        };
        click(&mut draft, "Use a template");
        idle(&mut draft, "account template").await;
        click(&mut draft, "Insert expression");
        assert!(draft.expression.contains("sample"));
        assert!(draft.expression.contains("synthetic"));
        assert!(draft.expression.contains("permit"));
        draft.builder.account = "second".into();
        frame(&mut draft, vec![]);
        draft.builder.tenant = "other".into();
        draft.builder.template = SafetyRuleTemplate::DenyAccount;
        idle(&mut draft, "changed template and selectors").await;
        click(&mut draft, "Replace expression");
        assert!(draft.expression.contains("second"));
        assert!(draft.expression.contains("other"));
        assert!(draft.expression.contains("deny"));
        assert!(!draft.expression.contains("sample"));
        assert!(!draft.expression.contains("synthetic"));
    }

    #[test]
    fn saving_a_preview_rechecks_the_read_directory() -> eyre::Result<()> {
        let root = tempfile::tempdir()?;
        let source = format!("permit --read-under '{}'", root.path().display());
        let preview = source.parse()?;
        verify_proposal_source(&source, &preview)?;
        root.close()?;
        assert!(verify_proposal_source(&source, &preview).is_err());
        Ok(())
    }

    #[test]
    fn human_read_proposal_offers_one_activation_action_per_revision() -> eyre::Result<()> {
        let dir = tempfile::tempdir()?;
        let store = AgentApprovalStore::new(dir.path().into());
        let profile = CommandProfileId::base();
        let draft = AgentChatShellRuleDraft::default();
        let pending = store.propose_rule(
            &profile,
            None,
            draft.target,
            draft.builder.expression()?,
            Some(draft.builder.template.label().into()),
        )?;
        let ctx = Context::default();
        let buttons = |record: &AgentRuleRecord| {
            let mut output = ctx.run_ui(RawInput::default(), |ui| {
                ui.horizontal(|ui| actions(ui, record));
            });
            output.textures_delta.clear();
            output
                .shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    Shape::Text(t) => Some(t.galley.text().to_owned()),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(buttons(&pending), ["Enable", "Delete"]);
        let policy =
            store.review_profile_rule(&profile, &pending.id, pending.current.revision, true)?;
        let enabled = policy
            .profile_records(&profile)?
            .iter()
            .find(|r| r.id == pending.id)
            .unwrap();
        assert_eq!(buttons(enabled), ["Disable"]);
        let update = store.propose_rule(
            &profile,
            Some(&pending.id),
            RuleTarget::Both,
            r#"deny --reason "Read access withdrawn""#.parse()?,
            None,
        )?;
        assert_eq!(update.active(), Some(&enabled.current));
        assert_eq!(buttons(&update), ["Apply update"]);
        let policy =
            store.review_profile_rule(&profile, &update.id, update.current.revision, false)?;
        let disabled = policy
            .profile_records(&profile)?
            .iter()
            .find(|r| r.id == pending.id)
            .unwrap();
        assert_eq!(buttons(disabled), ["Enable", "Delete"]);
        Ok(())
    }

    #[test]
    fn rule_links_open_details_and_deletion_checks_the_displayed_revision() -> eyre::Result<()> {
        let dir = tempfile::tempdir()?;
        let store = AgentApprovalStore::new(dir.path().into());
        let profile = CommandProfileId::base();
        let id = "first-rule".parse()?;
        let pending = store.propose_rule(
            &profile,
            Some(&id),
            RuleTarget::Both,
            "permit".parse()?,
            Some("Long description ".repeat(400)),
        )?;
        let ctx = Context::default();
        let records = [pending];
        let frame = |width, events| {
            let mut open = None;
            let mut action = None;
            let mut output = ctx.run_ui(
                RawInput {
                    events,
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(width, 300.))),
                    ..Default::default()
                },
                |ui| {
                    action = show_rule_reviews(ui, &profile, &records, &mut open);
                },
            );
            output.textures_delta.clear();
            (output, open, action)
        };
        let click = |width, label: &str| {
            let (out, _, _) = frame(width, vec![]);
            let pos = out
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    Shape::Text(t) if t.galley.text() == label => {
                        let point = t.visual_bounding_rect().center();
                        shape.clip_rect.contains(point).then_some(point)
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("missing {label} at width {width}"));
            let button = |pressed| Event::PointerButton {
                pos,
                pressed,
                button: PointerButton::Primary,
                modifiers: Modifiers::NONE,
            };
            frame(width, vec![Event::PointerMoved(pos), button(true)]);
            frame(width, vec![button(false)])
        };
        assert_eq!(
            click(445., "first-rule").1,
            Some(PortalTabOpen::Current(PortalTabTarget::RuleProfile {
                profile: profile.clone(),
                rule: Some(id.clone())
            }))
        );
        let (_, _, action) = click(1100., "Delete");
        let (selected, decision) = action.expect("inactive proposals can be deleted");
        assert_eq!(decision, SafetyRuleReviewDecision::Delete);
        assert!(
            store
                .delete_profile_rule(&profile, &selected.id, selected.current.revision + 1)
                .is_err()
        );
        store.delete_profile_rule(&profile, &selected.id, selected.current.revision)?;
        assert!(!store.load()?.rule_records().iter().any(|r| r.id == id));
        Ok(())
    }
}
