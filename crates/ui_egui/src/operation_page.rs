use crate::app::MyApp;
use crate::background_load::launch;
use crate::background_load::receive;
use crate::format_timestamp;
use crate::notebook_cell::notebook_authorization_policy::ApprovalPrompt;
use crate::notebook_cell::notebook_authorization_policy::NotebookAuthorizationPolicy;
use crate::notebook_registry::NotebookRegistry;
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
use cloud_terrastodon_shell::PaneSemanticsSnapshot;
use cloud_terrastodon_shell::PortalTabUiState;
use cloud_terrastodon_shell::ScrollState;
use cloud_terrastodon_shell::SemanticActionKind;
use cloud_terrastodon_shell::SemanticNode;
use cloud_terrastodon_shell::SemanticRole;
use cloud_terrastodon_shell::ShellNotebookCell;
use cloud_terrastodon_shell::SplitDirection;
use cloud_terrastodon_shell::TablePresentation;
use cloud_terrastodon_shell::UiNode;
use cloud_terrastodon_shell::mod_store;
use cloud_terrastodon_shell::resolve_area_constraints;
use eframe::egui::Align;
use eframe::egui::Context;
use eframe::egui::Grid;
use eframe::egui::Rect;
use eframe::egui::ScrollArea;
use eframe::egui::TextEdit;
use eframe::egui::Ui;
use eframe::egui::UiBuilder;
use eframe::egui::vec2;
use eyre::Result;
use eyre::WrapErr;
use eyre::ensure;
use eyre::eyre;
use facet_reflect::Peek;
use jiff::Timestamp;
use std::collections::BTreeMap;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::mpsc;
use std::time::Duration;
use teamy_cancellation::CancellationToken;
use tokio::runtime::Handle;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::mpsc::unbounded_channel;
use tokio::task::spawn_blocking;

type Row = BTreeMap<String, String>;
type PageContent = (Vec<Row>, Option<UiNode>);
type PendingRun = (mpsc::Receiver<Result<PageContent>>, CancellationToken);

/// Results are transient. The tab history contains only the address and
/// owner, never an approval, credentials or a copy of service data.
#[derive(Default)]
pub(crate) struct OperationPage {
    pub generation: u64,
    prompts: Option<UnboundedReceiver<ApprovalPrompt>>,
    prompt: Option<ApprovalPrompt>,
    grant: Option<mpsc::Receiver<Result<()>>>,
    grant_error: Option<eyre::Report>,
    source: Option<(String, String)>,
    pending: Option<PendingRun>,
    result: Option<Result<PageContent>>,
    loaded: Option<Timestamp>,
    editors: HashMap<String, String>,
    new_notebook: Option<(String, String)>,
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
            *self = Self::default();
            self.source = Some(key);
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
        context: Context,
        prompts: UnboundedSender<ApprovalPrompt>,
    ) -> Result<CloudTerrastodonExecutor> {
        let mut scope = executor
            .scope_context()
            .clone()
            .with_surface(ExpressionSurface::Omnibar);
        scope.tool_call_id = None;
        let executor = executor
            .with_scope_context(scope)
            .with_caller(executor.caller().clone());
        // The profile excludes ctmp operations from automatic read permits.
        // Only the interactive policy should resolve asks against the shared log.
        let policy = CommandProfilePolicy::new(
            CommandProfile::read_only()?,
            store.load()?.shell_rules().to_vec(),
            log,
        );
        Ok(
            executor.with_authorization_policy(Arc::new(NotebookAuthorizationPolicy::new(
                policy,
                context,
                prompts,
                executor.cancellation().clone(),
            ))),
        )
    }
    async fn execute(
        executor: CloudTerrastodonExecutor,
        address: OperationAddress,
        owner: String,
        store: AgentApprovalStore,
        context: Context,
        prompts: UnboundedSender<ApprovalPrompt>,
    ) -> Result<PageContent> {
        // Even resolving a page can read the catalogue. Keep it with the
        // other file-backed checks on a blocking worker.
        let (expression, executor) = spawn_blocking(move || {
            let (expression, stage) = address.resolve()?;
            if stage.operation_name != owner {
                let snapshot = mod_store()?.snapshot()?;
                ensure!(
                    OperationAddress::destinations(&snapshot).into_iter().any(
                        |(id, _, _, page)| id == owner
                            && page.pipeline == address.pipeline
                            && page.source == address.source
                            && stage.operation_name.split('/').nth(2) == id.split('/').next()
                    ),
                    "page owner changed"
                );
            }
            let log = OperationAuthorizationDecisionLog::open_shared(store.decision_log_path())?;
            let executor = Self::page_executor(executor, store, log, context, prompts)?;
            eyre::Ok((expression, executor))
        })
        .await
        .wrap_err("Operation setup stopped")??;
        let prepared = expression.prepare_read_only(&executor, None).await?;
        let result = prepared.invoke(&executor).await?;
        if let Some(tree) = result.peek_facet().and_then(|v| v.get::<UiNode>().ok()) {
            tree.validate_bounds()?;
            return Ok((vec![], Some(tree.clone())));
        }
        Ok((OperationPage::rows(&result)?, None))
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

    fn show_rows(&mut self, ui: &mut Ui, state: &mut PortalTabUiState) {
        // A failed save also drops the approval sender. The resulting run
        // cancellation must never replace the reason the save failed.
        if let Some(Err(error)) = receive(&mut self.grant) {
            self.grant_error = Some(error.wrap_err("Could not save permission"));
        }
        if let Some(error) = &self.grant_error {
            ui.colored_label(ui.visuals().error_fg_color, format!("{error:#}"));
            if ui.button("Dismiss").clicked() {
                self.grant_error = None;
            }
        }
        if let Some((rx, cancel)) = &self.pending {
            match rx.try_recv() {
                Ok(result) => {
                    self.loaded = Some(Timestamp::now());
                    state.revision += 1;
                    state.semantics = None;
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
                    ui.ctx().request_repaint_after(Duration::from_millis(100));
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    let error = if cancel.is_cancelled() {
                        eyre!("operation cancelled")
                    } else {
                        eyre!("Operation worker stopped before returning a result")
                    };
                    self.pending = None;
                    self.result = Some(Err(error));
                }
            }
        }
        let Some(result) = &self.result else {
            return;
        };
        let (rows, tree) = match result {
            Ok(rows) => rows,
            Err(e) => {
                ui.colored_label(ui.visuals().error_fg_color, format!("{e:#}"));
                return;
            }
        };
        if let Some(at) = self.loaded {
            ui.weak(format!("Snapshot {}", format_timestamp(at)));
        }
        if let Some(tree) = tree {
            state.hovered_node = None;
            let mut nodes = vec![SemanticNode::guest("pane", SemanticRole::Pane, "Page")];
            Self::render_node(
                ui,
                tree,
                state,
                &mut self.editors,
                &mut self.new_notebook,
                &mut nodes,
                &mut 0,
            );
            state.semantics = Some(PaneSemanticsSnapshot {
                generation: state.generation,
                revision: state.revision,
                root: "pane".into(),
                focused: state.focused_node.clone(),
                nodes,
            });
            return;
        }
        let table = &state.table;
        let visible = Self::visible(rows, table);
        ui.label(format!("{} of {} rows", visible.len(), rows.len()));
        let Some(first) = rows.first() else {
            return;
        };
        let output = ScrollArea::both()
            .id_salt(state.tab_id)
            .scroll_offset(vec2(state.scroll.offset_x, state.scroll.offset_y))
            .show(ui, |ui| {
                Grid::new(("operation-results", state.tab_id))
                    .striped(true)
                    .show(ui, |ui| {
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
                            let reveal =
                                !table.reveal.is_empty() && row.get("id") == Some(&table.reveal);
                            for key in first.keys() {
                                let text = row.get(key).map(String::as_str).unwrap_or_default();
                                let response = if key == "id" {
                                    let selected = state.selected_ids.iter().any(|id| id == text);
                                    let response = ui.selectable_label(selected, text);
                                    if response.clicked() {
                                        if selected {
                                            state.selected_ids.retain(|id| id != text)
                                        } else {
                                            state.selected_ids.push(text.to_owned())
                                        }
                                        state.revision += 1;
                                    }
                                    response
                                } else if reveal {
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
        let scroll = ScrollState {
            offset_x: output.state.offset.x,
            offset_y: output.state.offset.y,
            content_width: output.content_size.x,
            content_height: output.content_size.y,
            viewport_width: output.inner_rect.width(),
            viewport_height: output.inner_rect.height(),
        };
        if state.scroll != scroll {
            state.scroll = scroll;
            state.revision += 1;
        }
    }
    fn render_node(
        ui: &mut Ui,
        node: &UiNode,
        state: &mut PortalTabUiState,
        editors: &mut HashMap<String, String>,
        notebook: &mut Option<(String, String)>,
        nodes: &mut Vec<SemanticNode>,
        next_table: &mut usize,
    ) {
        match node {
            UiNode::Split {
                direction,
                constraints,
                children,
            } => {
                let horizontal = *direction == SplitDirection::Horizontal;
                let size = ui.available_size();
                let (area, _) = ui.allocate_exact_size(size, eframe::egui::Sense::hover());
                let mut start = area.min;
                for (i, (child, n)) in children
                    .iter()
                    .zip(resolve_area_constraints(
                        if horizontal { size.x } else { size.y } as u32,
                        constraints,
                    ))
                    .enumerate()
                {
                    let extent = if horizontal {
                        vec2(n as f32, size.y)
                    } else {
                        vec2(size.x, n as f32)
                    };
                    let rect = Rect::from_min_size(start, extent);
                    if n > 0 {
                        let mut pane = ui.new_child(UiBuilder::new().id_salt(i).max_rect(rect));
                        pane.set_clip_rect(ui.clip_rect().intersect(rect));
                        Self::render_node(
                            &mut pane, child, state, editors, notebook, nodes, next_table,
                        );
                    }
                    if horizontal {
                        start.x += extent.x
                    } else {
                        start.y += extent.y
                    }
                }
            }
            UiNode::Text(v) => {
                ui.label(&v.text);
            }
            UiNode::Icon(v) => {
                ui.label(&v.glyph);
            }
            UiNode::Status(v) => {
                ui.weak(&v.message);
            }
            UiNode::Card(v) => {
                ui.group(|ui| {
                    ui.strong(&v.title);
                    ui.label(&v.body);
                });
            }
            UiNode::List(v) => {
                for item in &v.items {
                    ui.label(item);
                }
            }
            UiNode::Table(v) => {
                let index = *next_table;
                *next_table += 1;
                let table = if state.table == TablePresentation::default() {
                    &v.presentation
                } else {
                    &state.table
                };
                let rows = Self::visible(&v.rows, table);
                let mut area = ScrollArea::both().id_salt(("operation-table", state.tab_id, index));
                // The tab exposes one scroll position to automation. Other
                // tables retain their own positions in egui.
                if index == 0 {
                    area = area.scroll_offset(vec2(state.scroll.offset_x, state.scroll.offset_y));
                }
                let output = area.show_rows(ui, 20., rows.len(), |ui, range| {
                    for row in &rows[range] {
                        ui.horizontal(|ui| {
                            for (k, v) in *row {
                                ui.strong(k);
                                ui.label(v);
                            }
                        });
                    }
                });
                let scroll = ScrollState {
                    offset_x: output.state.offset.x,
                    offset_y: output.state.offset.y,
                    content_width: output.content_size.x,
                    content_height: output.content_size.y,
                    viewport_width: output.inner_rect.width(),
                    viewport_height: output.inner_rect.height(),
                };
                if index == 0 && state.scroll != scroll {
                    state.scroll = scroll;
                    state.revision += 1;
                }
            }
            UiNode::ActionCell(cell) => {
                let mut semantic =
                    SemanticNode::guest(&cell.id, SemanticRole::ActionCell, &cell.label);
                semantic.actions = vec![SemanticActionKind::Expand, SemanticActionKind::Collapse];
                nodes.push(semantic);
                let open = state.expanded_action_cells.contains(&cell.id);
                let response = ui.selectable_label(open, &cell.label);
                if response.hovered() {
                    state.hovered_node = Some(cell.id.clone());
                }
                if state.focused_node.as_ref() == Some(&cell.id)
                    && !response.has_focus()
                    && !response.lost_focus()
                {
                    response.request_focus();
                }
                if response.gained_focus() {
                    state.focused_node = Some(cell.id.clone());
                    state.revision += 1;
                }
                if response.lost_focus() && state.focused_node.as_ref() == Some(&cell.id) {
                    state.focused_node = None;
                    state.revision += 1;
                }
                if response.clicked() {
                    state.set_expanded(&cell.id, !open)
                }
                if state.expanded_action_cells.contains(&cell.id) {
                    let source = editors
                        .entry(cell.id.clone())
                        .or_insert_with(|| cell.expression.clone());
                    ui.add(TextEdit::multiline(source).code_editor());
                    if ui.button("Review in notebook").clicked() {
                        *notebook = Some((cell.label.clone(), source.clone()))
                    }
                }
            }
        }
    }
}
impl Drop for OperationPage {
    fn drop(&mut self) {
        if let Some((_, token)) = &self.pending {
            token.request_cancel("Page disposed");
        }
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
        let state = self.tabs.active_ui_mut();
        let mut address = address;
        address.table = state.table.clone();
        let page = OperationPage::for_tab(&mut self.operation_pages, tab, &owner, &address);
        if page.generation != state.generation {
            *page = OperationPage::default();
            page.bind(&owner, &address);
            page.generation = state.generation;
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
        if page.pending.is_none() && page.grant.is_none() && ui.button("Refresh").clicked() {
            let (tx, rx) = unbounded_channel();
            page.prompts = Some(rx);
            page.prompt = None;
            let run = self.run_operation_page(ui, &owner, &address, tx);
            let page = self.operation_pages.entry(tab).or_default();
            match run {
                Ok(pending) => {
                    page.pending = Some(pending);
                    let state = self.tabs.active_ui_mut();
                    state.semantics = None;
                    state.expanded_action_cells.clear();
                    state.revision += 1;
                    page.editors.clear();
                    page.result = None;
                }
                Err(error) => page.result = Some(Err(error)),
            }
        }
        let page = self.operation_pages.entry(tab).or_default();
        page.show_rows(ui, self.tabs.active_ui_mut());
        if page.pending.is_none() {
            page.prompts = None;
            page.prompt = None;
        }
        if page
            .prompt
            .as_ref()
            .is_some_and(|(_, sender)| sender.is_closed())
        {
            page.prompt = None;
        }
        if page.prompt.is_none() && page.grant.is_none() {
            page.prompt = page.prompts.as_mut().and_then(|rx| rx.try_recv().ok());
        }
        if let Some((approval, _)) = &mut page.prompt {
            ui.strong("Waiting for permission");
            if approval.show(ui)
                && let Some((approval, sender)) = page.prompt.take()
            {
                let store = self.agent_chat.approval_store();
                page.grant = Some(launch(ui, move || {
                    if !sender.is_closed() {
                        let log = OperationAuthorizationDecisionLog::open_shared(
                            store.decision_log_path(),
                        )?;
                        let _ = sender.send(approval.submit(&log)?);
                    }
                    Ok(())
                }));
            }
        }
        if let Some((title, source)) = self
            .operation_pages
            .get_mut(&tab)
            .and_then(|p| p.new_notebook.take())
        {
            self.notebooks.start(ui, move |store| {
                NotebookRegistry::create(&store, title, vec![ShellNotebookCell::Code(source)])
            });
            PortalTabOpen::Current(PortalTabTarget::Page(
                crate::portal_page::PortalPage::Notebooks,
            ))
            .apply(self);
        }
    }
    fn run_operation_page(
        &mut self,
        ui: &Ui,
        owner: &str,
        address: &OperationAddress,
        prompts: UnboundedSender<ApprovalPrompt>,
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
                    let result = OperationPage::execute(
                        executor,
                        address,
                        owner,
                        store,
                        context.clone(),
                        prompts,
                    )
                    .await;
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
    fn independent_idle_frames() -> Result<()> {
        use cloud_terrastodon_shell::PortalTabUiPatch;
        let ctx = eframe::egui::Context::default();
        let mut tabs = PortalTabs::default();
        let address = "ct az subscription list | table".parse::<OperationAddress>()?;
        let target = PortalTabTarget::Operation {
            owner: "test".into(),
            address: Box::new(address.clone()),
        };
        tabs.navigate_current(target.clone());
        let first = tabs.active_id();
        let second = tabs.open_background(target);
        let state = tabs.active_ui_mut();
        state.scroll.content_height = 900.;
        state.scroll.viewport_height = 100.;
        state.apply(PortalTabUiPatch {
            scroll_fraction_y: Some(0.5),
            table: Some(TablePresentation {
                search: "needle".into(),
                ..Default::default()
            }),
            expanded_action_cells: Some(vec!["cell".into()]),
            ..Default::default()
        })?;
        let mut pages = HashMap::new();
        for _ in 0..4 {
            let mut frame = ctx.run_ui(Default::default(), |ui| {
                for id in [first, second] {
                    let page = OperationPage::for_tab(&mut pages, id, "test", &address);
                    let state = &mut tabs.tab_mut(id).unwrap().ui;
                    page.show_rows(ui, state);
                    assert!(page.pending.is_none() && page.result.is_none());
                    assert_eq!(state.scroll.offset_y, if id == first { 400. } else { 0. });
                    assert_eq!(state.table.search.is_empty(), id == second);
                    assert_eq!(state.expanded_action_cells.is_empty(), id == second);
                }
            });
            frame.textures_delta.clear();
        }
        Ok(())
    }
    #[test]
    fn split_operations_keep_drafts_and_results() -> Result<()> {
        let ctx = eframe::egui::Context::default();
        ctx.enable_accesskit();
        let mut tabs = PortalTabs::default();
        let address = "ct az subscription list | table".parse::<OperationAddress>()?;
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
                            send.send(Ok((vec![Row::from([("name".into(), owner.into())])], None)))
                                .unwrap();
                            page.pending = Some((receive, CancellationToken::new()));
                        }
                        assert_eq!(page.draft.as_ref().unwrap().table.search, owner);
                        page.show_rows(column, &mut tabs.tab_mut(id).unwrap().ui);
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
    fn grant_failure_survives_the_following_approval_cancellation() {
        let ctx = Context::default();
        ctx.enable_accesskit();
        let (save, grant) = mpsc::channel();
        let (run, pending) = mpsc::channel();
        let mut page = OperationPage::default();
        page.grant.replace(grant);
        page.pending.replace((pending, CancellationToken::new()));
        let mut state = PortalTabUiState::default();
        let mut frame = || {
            let mut output = ctx.run_ui(Default::default(), |ui| page.show_rows(ui, &mut state));
            output.textures_delta.clear();
            let tree = output.platform_output.accesskit_update.unwrap();
            assert!(tree.nodes.iter().any(|(_, node)| {
                node.value()
                    .or(node.label())
                    .is_some_and(|text| text.contains("permission denied"))
            }));
        };
        save.send(Err(
            eyre!("permission denied").wrap_err("writing decision log")
        ))
        .unwrap();
        frame();
        run.send(Err(eyre!("Approval cancelled"))).unwrap();
        frame();
        frame();
        assert!(page.pending.is_none());
    }

    #[test]
    fn unexpected_disconnect_reports_a_worker_failure() {
        let (sender, pending) = mpsc::channel();
        drop(sender);
        let mut page = OperationPage::default();
        page.pending.replace((pending, CancellationToken::new()));
        let ctx = Context::default();
        ctx.run_ui(Default::default(), |ui| {
            page.show_rows(ui, &mut PortalTabUiState::default());
        })
        .textures_delta
        .clear();
        let Some(Err(error)) = &page.result else {
            panic!("The worker disconnected without a result");
        };
        assert!(format!("{error:#}").contains("worker stopped"));
    }

    #[test]
    fn split_result_grids_keep_independent_column_widths() {
        use eframe::egui::Pos2;

        let ctx = Context::default();
        ctx.enable_accesskit();
        let mut tabs = PortalTabs::default();
        let first = tabs.active_id();
        let second = tabs.open_background(tabs.active().clone());
        let mut pages = HashMap::new();
        let wide = "a much longer first column in the left pane";
        for (id, value, label) in [(first, wide, "left"), (second, "x", "right")] {
            let row = Row::from([("a".into(), value.into()), ("b".into(), label.into())]);
            let page = pages.entry(id).or_insert_with(OperationPage::default);
            page.result = Some(Ok((vec![row], None)));
        }

        for pass in 0..3 {
            let mut output = ctx.run_ui(Default::default(), |ui| {
                // Anonymous child UIs share a stable parent ID. A constant
                // grid ID would reuse the other pane's column measurements.
                for (tab, x) in [(first, 0.0), (second, 540.0)] {
                    let rect = Rect::from_min_size(Pos2::new(x, 0.0), vec2(520.0, 350.0));
                    let mut pane = ui.new_child(UiBuilder::new().max_rect(rect));
                    pages
                        .get_mut(&tab)
                        .unwrap()
                        .show_rows(&mut pane, &mut tabs.tab_mut(tab).unwrap().ui);
                }
            });
            output.textures_delta.clear();
            if pass > 0 {
                let tree = output.platform_output.accesskit_update.unwrap();
                let x = |label: &str| {
                    tree.nodes
                        .iter()
                        .find(|(_, node)| node.value().or(node.label()) == Some(label))
                        .unwrap()
                        .1
                        .bounds()
                        .unwrap()
                        .x0
                };
                assert!(x("left") - x(wide) > x("right") - x("x"));
            }
        }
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
        let mut page = OperationPage::default();
        page.pending.replace((rx, token.clone()));
        let mut frame = |events| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ui| page.show_rows(ui, &mut PortalTabUiState::default()),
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
                for source in ["agent prompt set hello", "echo hello"] {
                    let page = OperationPage::page_executor(
                        executor.clone(),
                        AgentApprovalStore::new(dir.path().into()),
                        log.clone(),
                        Context::default(),
                        unbounded_channel().0,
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
                        Some(ExpressionSurface::Omnibar)
                    );
                    assert!(page.evaluate_authorization_request(&request).await.is_err());
                    assert_eq!(log.revision(), revision);
                }
                eyre::Ok(())
            })
            .await
    }
    #[tokio::test]
    async fn foreign_page_approval_is_consumed_without_chat_disclosure() -> Result<()> {
        use cloud_terrastodon_cache::WorkCache;
        use cloud_terrastodon_execution::AnonymousAuthenticationProvider;
        use cloud_terrastodon_shell::CloudTerrastodonShellExpression;
        use std::time::Duration;
        CancellationToken::new()
            .with_async_scope(async |scope| {
                let dir = tempfile::tempdir()?;
                let log = OperationAuthorizationDecisionLog::in_memory();
                let ctx = Context::default();
                ctx.enable_accesskit();
                let (tx, mut rx) = unbounded_channel();
                let page = OperationPage::page_executor(
                    CloudTerrastodonExecutor::new(
                        WorkCache::temporary()?,
                        Arc::new(AnonymousAuthenticationProvider),
                        scope,
                    ),
                    AgentApprovalStore::new(dir.path().into()),
                    log.clone(),
                    ctx.clone(),
                    tx,
                )?;
                let mut request = "echo hello"
                    .parse::<CloudTerrastodonShellExpression>()?
                    .review_notebook_with_variables(&Default::default())?
                    .unwrap()[0]
                    .decision_for_executor(&page);
                request.operation = "ctmp/test/build/read".into();
                request
                    .subspace_snapshot
                    .as_mut()
                    .unwrap()
                    .operation
                    .clone_from(&request.operation);
                request.scope_context.attempt_id =
                    Some("00000000-0000-4000-8000-000000000001".parse()?);
                assert!(request.scope_context.tool_call_id.is_none());
                let review = async {
                    let (mut approval, sender) = rx.recv().await.unwrap();
                    let mut out = ctx.run_ui(Default::default(), |ui| {
                        approval.show(ui);
                    });
                    out.textures_delta.clear();
                    let nodes = out.platform_output.accesskit_update.unwrap().nodes;
                    assert!(!nodes.iter().any(|(_, n)| matches!(
                        n.label().or(n.value()),
                        Some("Share automatically" | "Review output first" | "Keep hidden")
                    )));
                    assert!(sender.send(approval.submit(&log)?).is_ok());
                    eyre::Ok(())
                };
                let (result, reviewed) = tokio::time::timeout(Duration::from_secs(5), async {
                    tokio::join!(page.evaluate_authorization_request(&request), review)
                })
                .await?;
                reviewed?;
                result?;
                eyre::Ok(())
            })
            .await
    }

    #[test]
    fn operation_page_address_round_trip() -> Result<()> {
        let text = "ct az subscription list --account primary --tenant 00000000-0000-0000-0000-000000000002 | table --filter location=canadacentral --sort name --descending --reveal b";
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
