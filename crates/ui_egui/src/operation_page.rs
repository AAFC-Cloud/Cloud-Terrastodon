use crate::app::MyApp;
use crate::portal_tab_open::PortalTabOpen;
use crate::portal_tab_target::PortalTabTarget;
use crate::reflected_value::ReflectedValue;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::ExecutionOrigin;
use cloud_terrastodon_execution::OperationAuthorizationArgumentMatch;
use cloud_terrastodon_execution::OperationAuthorizationDecisionResponse;
use cloud_terrastodon_execution::OperationAuthorizationPermitDetails;
use cloud_terrastodon_execution::OperationAuthorizationScope;
use cloud_terrastodon_shell::CommandProfile;
use cloud_terrastodon_shell::CommandProfilePolicy;
use cloud_terrastodon_shell::OperationAddress;
use cloud_terrastodon_shell::TablePresentation;
use eframe::egui::Align;
use eframe::egui::Grid;
use eframe::egui::ScrollArea;
use eframe::egui::Ui;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use facet_reflect::Peek;
use jiff::Timestamp;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::mpsc;
use tokio::runtime::Handle;

type Row = BTreeMap<String, String>;

/// Results are transient. The tab history contains only the address and
/// owner, never an approval, credentials or a copy of service data.
#[derive(Default)]
pub(crate) struct OperationPage {
    source: Option<(String, String)>,
    pending: Option<mpsc::Receiver<Result<Vec<Row>>>>,
    result: Option<Result<Vec<Row>>>,
    draft: Option<OperationAddress>,
    previous: Option<OperationAddress>,
    revealed: Option<String>,
}

impl OperationPage {
    async fn execute(
        executor: cloud_terrastodon_execution::CloudTerrastodonExecutor,
        address: OperationAddress,
        owner: String,
        path: std::path::PathBuf,
    ) -> Result<Vec<Row>> {
        let (expression, stage) = address.resolve()?;
        if stage.operation_name != owner {
            let snapshot = cloud_terrastodon_shell::mod_store()?.snapshot()?;
            ensure!(
                OperationAddress::destinations(&snapshot)
                    .into_iter()
                    .any(|(id, _, _, page)| id == owner
                        && page.source == address.source
                        && stage.operation_name.split('/').nth(2) == id.split('/').next()),
                "page owner changed"
            );
        }
        let log =
            cloud_terrastodon_execution::OperationAuthorizationDecisionLog::open_shared(path)?;
        let scope = executor.scope_context().clone().with_fresh_tool_call_id();
        let call = scope
            .tool_call_id
            .clone()
            .ok_or_else(|| eyre!("missing page scope"))?;
        let profile = CommandProfile::strict_ask()?;
        if stage.built_in()?.is_none() {
            log.record_decision(OperationAuthorizationDecisionResponse::permit(
                OperationAuthorizationPermitDetails {
                    permit_id: OperationAuthorizationPermitDetails::new_permit_id(),
                    operation: stage.operation_name.clone(),
                    granted_at: Timestamp::now(),
                    grant_timespan: None,
                    execution_timeout: None,
                    max_uses: Some(1),
                    scope: OperationAuthorizationScope::ToolCall(call),
                    argument_match: OperationAuthorizationArgumentMatch::StructurallyEquivalent(
                        stage
                            .canonical_arguments
                            .clone()
                            .ok_or_else(|| eyre!("missing arguments"))?,
                    ),
                    approved_subspace_snapshot: stage.subspace_snapshot(),
                    rule_id: None,
                    note: Some("Run operation page once".into()),
                },
            ))?;
        }
        let executor = executor
            .with_origin(ExecutionOrigin::User)
            .with_scope_context(scope)
            .with_authorization_policy(Arc::new(CommandProfilePolicy::new(profile, vec![], log)));
        let prepared = expression.prepare_read_only(&executor, None).await?;
        let result = prepared.invoke(&executor).await?;
        OperationPage::rows(&result)
    }

    fn row(value: Peek<'_, 'static>) -> Row {
        let text = |field| {
            ReflectedValue::from_peek(field)
                .table_text()
                .unwrap_or_default()
        };
        if let Ok(record) = value.into_struct() {
            return record
                .ty()
                .fields
                .iter()
                .filter(|field| {
                    !field.is_sensitive() && !field.should_skip_serializing_unconditional()
                })
                .filter_map(|field| {
                    Some((
                        field.effective_name().to_owned(),
                        text(record.field_by_name(field.name).ok()?),
                    ))
                })
                .collect();
        }
        if let Ok(dynamic) = value.into_dynamic_value()
            && let Some(entries) = dynamic.object_iter()
        {
            return entries
                .map(|(name, field)| (name.to_owned(), text(field)))
                .collect();
        }
        BTreeMap::from([("value".into(), text(value))])
    }

    fn rows(output: &CliOutput) -> Result<Vec<Row>> {
        ensure!(!output.is_failure(), "operation failed");
        let value = output
            .peek_facet_rows()
            .or_else(|| output.peek_facet())
            .ok_or_else(|| eyre!("no structured rows"))?;
        if let Ok(list) = value.into_list_like() {
            return Ok(list.iter().map(Self::row).collect());
        }
        if let Ok(dynamic) = value.into_dynamic_value()
            && let Some(items) = dynamic.array_iter()
        {
            return Ok(items.map(Self::row).collect());
        }
        Ok(vec![Self::row(value)])
    }

    fn visible<'a>(rows: &'a [Row], table: &TablePresentation) -> Vec<&'a Row> {
        let search = table.search.to_lowercase();
        let mut result = rows
            .iter()
            .filter(|row| {
                if let Some((k, v)) = table.filter.split_once('=')
                    && !row.get(k).is_some_and(|s| s.eq_ignore_ascii_case(v))
                {
                    return false;
                }
                search.is_empty() || row.values().any(|v| v.to_lowercase().contains(&search))
            })
            .collect::<Vec<_>>();
        result.sort_by(|a, b| {
            a.get(&table.group).cmp(&b.get(&table.group)).then_with(|| {
                let order = a.get(&table.sort).cmp(&b.get(&table.sort));
                if table.descending {
                    order.reverse()
                } else {
                    order
                }
            })
        });
        result
    }

    fn show_rows(&mut self, ui: &mut Ui, table: &TablePresentation) {
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok(result) => {
                    self.result = Some(result);
                    self.pending = None;
                    self.revealed = None;
                }
                Err(mpsc::TryRecvError::Empty) => {
                    ui.spinner();
                }
                Err(_) => {
                    self.pending = None;
                    self.result = Some(Err(eyre!("operation cancelled")));
                }
            }
        }
        let Some(result) = &self.result else {
            return;
        };
        let rows = match result {
            Ok(rows) => rows,
            Err(e) => {
                ui.colored_label(ui.visuals().error_fg_color, format!("{e:#}"));
                return;
            }
        };
        let visible = Self::visible(rows, table);
        ui.label(format!("{} of {} rows", visible.len(), rows.len()));
        let Some(first) = rows.first() else {
            return;
        };
        ScrollArea::both().show(ui, |ui| {
            Grid::new("operation-results").striped(true).show(ui, |ui| {
                for key in first.keys() {
                    ui.strong(key);
                }
                ui.end_row();
                let mut group = None;
                for row in visible {
                    if let Some(name) = row.get(&table.group)
                        && group != Some(name)
                    {
                        group = Some(name);
                        ui.strong(name);
                        ui.end_row();
                    }
                    let reveal = !table.reveal.is_empty() && row.get("id") == Some(&table.reveal);
                    for key in first.keys() {
                        let text = row.get(key).map(String::as_str).unwrap_or_default();
                        let response = if reveal {
                            ui.strong(text)
                        } else {
                            ui.label(text)
                        };
                        if reveal && self.revealed.as_ref() != Some(&table.reveal) {
                            response.scroll_to_me(Some(Align::Center));
                            self.revealed = Some(table.reveal.clone());
                        }
                    }
                    ui.end_row();
                }
            });
        });
    }
}

impl MyApp {
    pub(crate) fn show_operation_page(
        &mut self,
        ui: &mut Ui,
        owner: String,
        address: OperationAddress,
    ) {
        let source = address.operation();
        let key = (owner.clone(), source.clone());
        if self.operation_page.source.as_ref() != Some(&key) {
            self.operation_page = OperationPage {
                source: Some(key),
                ..Default::default()
            };
        }
        if self.operation_page.previous.as_ref() != Some(&address) {
            self.operation_page.previous = Some(address.clone());
            self.operation_page.draft = Some(address.clone());
            self.operation_page.revealed = None;
        }
        let mut allowed = true;
        if let Some((version, _)) = owner.split_once('/')
            && version.contains('@')
        {
            allowed = self
                .mods
                .inventory(ui)
                .is_some_and(|s| s.require_active(version).is_ok());
        } else if let Some(rest) = owner.strip_prefix("ctmp/")
            && let Some(version) = rest.split('/').nth(1)
        {
            allowed = self
                .mods
                .inventory(ui)
                .is_some_and(|s| s.require_active(version).is_ok());
        }
        if !allowed {
            ui.label("This provider version is inactive. Open Mods to review it.");
            return;
        }
        ui.monospace(address.to_string());
        let Some(draft) = self.operation_page.draft.as_mut() else {
            ui.weak("No draft is available for this operation.");
            return;
        };
        if matches!(
            address.source.first().map(String::as_str),
            Some("azure" | "az")
        ) {
            ui.horizontal_wrapped(|ui| {
                for (name, label) in [("--account", "Account"), ("--tenant", "Tenant")] {
                    let mut value = draft.option(name).unwrap_or_default().to_owned();
                    ui.label(label);
                    if ui.text_edit_singleline(&mut value).changed() {
                        draft.set_option(name, &value);
                    }
                }
            });
        }
        ui.horizontal_wrapped(|ui| {
            let table = &mut draft.table;
            for (name, value) in [
                ("Search", &mut table.search),
                ("Filter field=value", &mut table.filter),
                ("Sort by", &mut table.sort),
                ("Group by", &mut table.group),
                ("Reveal ID", &mut table.reveal),
            ] {
                ui.label(name);
                ui.add(eframe::egui::TextEdit::singleline(value).desired_width(115.));
            }
            ui.checkbox(&mut table.descending, "Descending");
        });
        if ui.button("Apply address").clicked() {
            let next = draft.clone();
            PortalTabOpen::Current(PortalTabTarget::Operation {
                owner,
                address: Box::new(next),
            })
            .apply(self);
            return;
        }
        if self.operation_page.pending.is_none()
            && ui.button("Approve and run once").clicked()
            && let Err(error) = self.run_operation_page(ui, &owner, &address)
        {
            self.operation_page.result = Some(Err(error));
        }
        self.operation_page.show_rows(ui, &address.table);
    }

    fn run_operation_page(
        &mut self,
        ui: &Ui,
        owner: &str,
        address: &OperationAddress,
    ) -> Result<()> {
        let address = address.clone();
        let owner = owner.to_owned();
        let path = self.agent_chat.approval_store().decision_log_path();
        let executor = self.work_cache.job_executor(&self.executor)?;
        let (send, receive) = mpsc::channel();
        let context = ui.ctx().clone();
        let _token = self.work_tracker.spawn_cancellable(
            executor.cancellation(),
            &Handle::current(),
            "Run operation page".into(),
            {
                let executor = executor.clone();
                async move |scope| {
                    let executor = executor.with_cancellation_scope(scope);
                    let result = OperationPage::execute(executor, address, owner, path).await;
                    let _ = send.send(result);
                    context.request_repaint();
                    Ok(())
                }
            },
        )?;
        self.operation_page.pending = Some(receive);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::portal_tabs::PortalTabs;

    #[test]
    fn operation_page_address_round_trip() -> Result<()> {
        let text = "ct az resource-group list --account primary --tenant 00000000-0000-0000-0000-000000000002 | table --filter location=canadacentral --sort name --descending --reveal b";
        let address = text.parse::<OperationAddress>()?;
        assert_eq!(address, address.to_string().parse()?);
        let mut tabs = PortalTabs::default();
        let target = |address| PortalTabTarget::Operation {
            owner: "test".into(),
            address: Box::new(address),
        };
        tabs.navigate_current(target(address.clone()));
        let mut edited = address.clone();
        edited.set_option("--account", "secondary");
        edited.table.search = "a | b".into();
        assert_eq!(edited, edited.to_string().parse()?);
        tabs.navigate_current(target(edited));
        assert!(tabs.back());
        assert_eq!(tabs.active(), &target(address.clone()));
        let mut rows = [
            ("a", "Alpha", "canadacentral"),
            ("b", "Bravo", "CanadaCentral"),
            ("c", "Charlie", "westus"),
        ]
        .map(|(id, name, location)| {
            Row::from([
                ("id".into(), id.into()),
                ("name".into(), name.into()),
                ("location".into(), location.into()),
            ])
        });
        for _ in 0..2 {
            let visible = OperationPage::visible(&rows, &address.table);
            assert_eq!(visible.len(), 2);
            assert_eq!(visible[0]["id"], address.table.reveal);
            rows.reverse();
        }
        assert!(
            "echo a ; echo b | table"
                .parse::<OperationAddress>()
                .is_err()
        );
        Ok(())
    }
}
