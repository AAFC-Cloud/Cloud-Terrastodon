use crate::app::MyApp;
use crate::portal_tab_id::PortalTabId;
use crate::portal_tab_open::PortalTabOpen;
use crate::portal_tab_target::PortalTabTarget;
use crate::reflected_value::ReflectedValue;
use cloud_terrastodon_app::CliOutput;
use cloud_terrastodon_execution::CloudTerrastodonExecutor;
use cloud_terrastodon_execution::ExpressionSurface;
use cloud_terrastodon_execution::OperationAuthorizationDecisionLog;
use cloud_terrastodon_shell::AgentApprovalStore;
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
use std::collections::BTreeMap;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::mpsc;
use teamy_cancellation::CancellationToken;
use tokio::runtime::Handle;

type Row = BTreeMap<String, String>;
type PendingRun = (mpsc::Receiver<Result<Vec<Row>>>, CancellationToken);

/// Results are transient. The tab history contains only the address and
/// owner, never an approval, credentials or a copy of service data.
#[derive(Default)]
pub(crate) struct OperationPage {
    source: Option<(String, String)>,
    pending: Option<PendingRun>,
    result: Option<Result<Vec<Row>>>,
    draft: Option<OperationAddress>,
    previous: Option<OperationAddress>,
    revealed: Option<String>,
}

impl OperationPage {
    fn for_tab<'a>(
        pages: &'a mut HashMap<PortalTabId, Self>,
        tab: PortalTabId,
        owner: &str,
        address: &OperationAddress,
    ) -> &'a mut Self {
        let page = pages.entry(tab).or_default();
        page.bind(owner, address);
        page
    }
    fn bind(&mut self, owner: &str, address: &OperationAddress) {
        let key = (owner.to_owned(), address.operation());
        if self.source.as_ref() != Some(&key) {
            *self = Self {
                source: Some(key),
                ..Default::default()
            };
        }
        if self.previous.as_ref() != Some(address) {
            self.previous = Some(address.clone());
            self.draft = Some(address.clone());
            self.revealed = None;
        }
    }
    fn page_executor(
        executor: CloudTerrastodonExecutor,
        store: AgentApprovalStore,
        log: OperationAuthorizationDecisionLog,
        foreign: bool,
    ) -> Result<CloudTerrastodonExecutor> {
        let scope = executor
            .scope_context()
            .clone()
            .with_fresh_tool_call_id()
            .with_surface(ExpressionSurface::Chrome);
        let mut executor = executor
            .with_scope_context(scope)
            .with_caller(executor.caller().clone());
        if foreign {
            executor = executor.with_authorization_policy(Arc::new(log.clone()));
        }
        Ok(
            executor.with_authorization_policy(Arc::new(CommandProfilePolicy::new(
                CommandProfile::read_only()?,
                store.load()?.shell_rules().to_vec(),
                log,
            ))),
        )
    }
    async fn execute(
        executor: CloudTerrastodonExecutor,
        address: OperationAddress,
        owner: String,
        store: AgentApprovalStore,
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
        let log = OperationAuthorizationDecisionLog::open_shared(store.decision_log_path())?;
        let executor = Self::page_executor(executor, store, log, stage.built_in()?.is_none())?;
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
        if let Some((rx, cancel)) = &self.pending {
            match rx.try_recv() {
                Ok(result) => {
                    self.result = Some(result);
                    self.pending = None;
                    self.revealed = None;
                }
                Err(mpsc::TryRecvError::Empty) => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        if cancel.is_cancelled() {
                            ui.weak("Cancelling…");
                        } else if ui.button("Cancel").clicked() {
                            cancel.request_cancel("Operation cancelled from tab");
                        }
                    });
                    ui.ctx()
                        .request_repaint_after(std::time::Duration::from_millis(100));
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
        let tab = self.tabs.active_id();
        let page = OperationPage::for_tab(&mut self.operation_pages, tab, &owner, &address);
        let provider = owner
            .split_once('/')
            .map(|(version, _)| version)
            .filter(|v| v.contains('@'))
            .or_else(|| owner.strip_prefix("ctmp/")?.split('/').nth(1));
        if let Some(version) = provider {
            let Some(snapshot) = self.mods.inventory(ui) else {
                self.mods.show_catalogue_status(ui);
                page.show_rows(ui, &address.table);
                return;
            };
            if snapshot.require_active(version).is_err() {
                ui.label("This provider version is inactive. Open Mods to review it.");
                page.show_rows(ui, &address.table);
                return;
            }
        }
        ui.monospace(address.to_string());
        let Some(draft) = page.draft.as_mut() else {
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
        if page.pending.is_none() && ui.button("Approve and run once").clicked() {
            let run = self.run_operation_page(ui, &owner, &address);
            let page = self.operation_pages.entry(tab).or_default();
            match run {
                Ok(pending) => {
                    page.pending = Some(pending);
                    page.result = None;
                }
                Err(error) => page.result = Some(Err(error)),
            }
        }
        self.operation_pages
            .entry(tab)
            .or_default()
            .show_rows(ui, &address.table);
    }
    fn run_operation_page(
        &mut self,
        ui: &Ui,
        owner: &str,
        address: &OperationAddress,
    ) -> Result<PendingRun> {
        let address = address.clone();
        let owner = owner.to_owned();
        let store = self.agent_chat.approval_store();
        let executor = self.work_cache.job_executor(&self.executor)?;
        let (send, receive) = mpsc::channel();
        let context = ui.ctx().clone();
        let token = self.work_tracker.spawn_cancellable(
            executor.cancellation(),
            &Handle::current(),
            "Run operation page".into(),
            {
                let executor = executor.clone();
                async move |scope| {
                    let executor = executor.with_cancellation_scope(scope);
                    let result = OperationPage::execute(executor, address, owner, store).await;
                    let _ = send.send(result);
                    context.request_repaint();
                    Ok(())
                }
            },
        )?;
        Ok((receive, token))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::portal_tabs::PortalTabs;

    #[test]
    fn split_operations_keep_drafts_and_results() -> Result<()> {
        let ctx = eframe::egui::Context::default();
        ctx.enable_accesskit();
        let mut tabs = PortalTabs::default();
        let address = "ct az resource-group list | table".parse::<OperationAddress>()?;
        let target = |name: &str| PortalTabTarget::Operation {
            owner: name.into(),
            address: Box::new(address.clone()),
        };
        tabs.navigate_current(target("first"));
        let first = tabs.active_id();
        tabs.open_kept(target("second"));
        let second = tabs.active_id();
        let pane = tabs.active_pane();
        tabs.split_tabs(
            &[second],
            pane,
            pane,
            crate::portal_split_side::PortalSplitSide::Right,
        );
        let mut pages = HashMap::new();
        for frame in 0..4 {
            let mut output = ctx.run_ui(Default::default(), |ui| {
                ui.columns(2, |columns| {
                    for (column, (id, owner)) in columns
                        .iter_mut()
                        .zip([(first, "first"), (second, "second")])
                    {
                        let page = OperationPage::for_tab(&mut pages, id, owner, &address);
                        if frame == 0 {
                            page.draft.as_mut().unwrap().table.search = owner.into();
                            let (send, receive) = mpsc::channel();
                            send.send(Ok(vec![Row::from([("name".into(), owner.into())])]))
                                .unwrap();
                            page.pending = Some((receive, CancellationToken::new()));
                        }
                        assert_eq!(page.draft.as_ref().unwrap().table.search, owner);
                        page.show_rows(column, &address.table);
                    }
                });
            });
            output.textures_delta.clear();
            let tree = output.platform_output.accesskit_update.unwrap();
            for name in ["first", "second"] {
                assert!(
                    tree.nodes
                        .iter()
                        .any(|(_, n)| n.value().or(n.label()) == Some(name))
                );
            }
        }
        Ok(())
    }
    #[test]
    fn cancel_requests_only_the_pending_operation() {
        use eframe::egui::accesskit::Action;
        use eframe::egui::accesskit::ActionRequest;
        use eframe::egui::accesskit::TreeId;
        use eframe::egui::{self};
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let (send, rx) = mpsc::channel();
        let token = CancellationToken::new();
        let mut page = OperationPage {
            pending: Some((rx, token.clone())),
            ..Default::default()
        };
        let mut frame = |events| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ui| page.show_rows(ui, &TablePresentation::default()),
            );
            output.textures_delta.clear();
            output.platform_output.accesskit_update.unwrap()
        };
        let tree = frame(vec![]);
        let target_node = tree
            .nodes
            .iter()
            .find(|(_, n)| n.label() == Some("Cancel"))
            .unwrap()
            .0;
        frame(vec![egui::Event::AccessKitActionRequest(ActionRequest {
            action: Action::Click,
            target_tree: TreeId::ROOT,
            target_node,
            data: None,
        })]);
        assert!(token.is_cancelled());
        drop(send);
        assert!(
            frame(vec![])
                .nodes
                .iter()
                .any(|(_, n)| n.value().or(n.label()) == Some("operation cancelled"))
        );
    }
    #[tokio::test]
    async fn page_policy_preserves_agent_and_never_issues_foreign_permits() -> Result<()> {
        use cloud_terrastodon_cache::WorkCache;
        use cloud_terrastodon_execution::AnonymousAuthenticationProvider;
        use cloud_terrastodon_execution::CallerPrincipal;
        use cloud_terrastodon_shell::CloudTerrastodonShellExpression;
        use cloud_terrastodon_shell::ShellVariables;
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let dir = tempfile::tempdir()?;
                let caller = CallerPrincipal::AgentChat {
                    chat_id: "a".into(),
                };
                let executor = CloudTerrastodonExecutor::new(
                    WorkCache::temporary()?,
                    Arc::new(AnonymousAuthenticationProvider),
                    scope,
                )
                .with_caller(caller.clone());
                let log = OperationAuthorizationDecisionLog::in_memory();
                let revision = log.revision();
                for (source, foreign) in [("agent prompt set hello", false), ("echo hello", true)] {
                    let page = OperationPage::page_executor(
                        executor.clone(),
                        AgentApprovalStore::new(dir.path().into()),
                        log.clone(),
                        foreign,
                    )?;
                    let stage = source
                        .parse::<CloudTerrastodonShellExpression>()?
                        .review_notebook_with_variables(&ShellVariables::default())?
                        .unwrap()
                        .remove(0);
                    let request = stage.decision_for_executor(&page);
                    assert_eq!(request.effective_caller(), caller);
                    assert_eq!(
                        request.scope_context.surface,
                        Some(ExpressionSurface::Chrome)
                    );
                    assert!(page.evaluate_authorization_request(&request).await.is_err());
                    assert_eq!(log.revision(), revision);
                }
                eyre::Ok(())
            })
            .await
    }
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
