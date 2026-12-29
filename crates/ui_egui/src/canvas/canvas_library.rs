use super::canvas_editor::CanvasEditor;
use super::canvas_editor_route::CanvasEditorRoute;
use super::canvas_file_command::CanvasFileCommand;
use super::canvas_refresh::CanvasRefresh;
use super::canvas_result::CanvasResult;
use super::canvas_session::CanvasSession;
use super::canvas_textures::CanvasTextures;
use super::canvas_view::CanvasView;
use super::canvas_worker::CanvasWorker;
use crate::app::MyApp;
use crate::background_load;
use crate::portal_page::PortalPage;
use crate::portal_tab_id::PortalTabId;
use crate::portal_tab_target::PortalTabTarget;
use crate::portal_tabs::PortalTabs;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountId;
use cloud_terrastodon_command::CancellationScope;
use cloud_terrastodon_excalidraw::CanvasDiscovery;
use cloud_terrastodon_excalidraw::CanvasDocument;
use cloud_terrastodon_excalidraw::CanvasId;
use cloud_terrastodon_excalidraw::CanvasInventory;
use cloud_terrastodon_excalidraw::CanvasSnapshot;
use cloud_terrastodon_excalidraw::CanvasStore;
use cloud_terrastodon_excalidraw::CanvasSummary;
use cloud_terrastodon_excalidraw::CanvasTitle;
use eframe::egui::Context;
use eyre::Result;
use eyre::bail;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::time::Duration;
use std::time::Instant;

type Task<T> = Option<Receiver<Result<T>>>;

/// Several newly opened splits can each need a full scene parse. Bound the
/// simultaneous reads. No document is rejected and completion wakes the
/// remaining visible panes so they get the next free slot.
const CONCURRENT_OPENS: usize = 3;

pub(crate) struct CanvasLibrary {
    pub(super) store: CanvasStore,
    pub(super) closing: bool,
    pub(super) editors: HashMap<CanvasId, CanvasEditor>,
    sessions: HashMap<CanvasId, CanvasSession>,
    // One pending window navigation. Consume only when its selected editor
    // has actually loaded. This never becomes a persisted tab route.
    pub(super) pending_route: Option<(CanvasId, CanvasEditorRoute)>,
    pub(super) textures: CanvasTextures,
    pub(super) rows: Vec<CanvasSummary>,
    pub(super) read_errors: Vec<String>,
    pub(super) folders: Vec<PathBuf>,
    pub(super) discovery: Option<CanvasDiscovery>,
    pub(super) scanning: Task<CanvasDiscovery>,
    pub(super) job: Task<CanvasResult>,
    origin: Option<(PortalTabId, u64)>,
    pub(super) inventory: CanvasRefresh<CanvasInventory>,
    pub(super) roots: CanvasRefresh<Vec<PathBuf>>,
    pub(super) loading: HashMap<CanvasId, Task<CanvasSnapshot>>,
    pub(super) load_error: HashMap<CanvasId, String>,
    pub(super) error: Option<String>,
    pub(super) unseen_failure: bool,
    pub(super) message: Option<String>,
    pub(super) name: String,
    pub(super) import_path: String,
    pub(super) focus_import: bool,
    pub(super) folder_path: String,
    pub(super) search: String,
}

impl Default for CanvasLibrary {
    fn default() -> Self {
        Self::new(CanvasStore::app_home())
    }
}

impl CanvasLibrary {
    pub(super) fn new(store: CanvasStore) -> Self {
        Self {
            store,
            closing: false,
            editors: HashMap::new(),
            sessions: HashMap::new(),
            pending_route: None,
            textures: CanvasTextures::default(),
            rows: Vec::new(),
            read_errors: Vec::new(),
            folders: Vec::new(),
            discovery: None,
            scanning: None,
            job: None,
            origin: None,
            inventory: CanvasRefresh::default(),
            roots: CanvasRefresh::default(),
            loading: HashMap::new(),
            load_error: HashMap::new(),
            error: None,
            unseen_failure: false,
            message: None,
            name: String::new(),
            import_path: String::new(),
            focus_import: false,
            folder_path: String::new(),
            search: String::new(),
        }
    }

    pub(crate) fn demo(account: CloudTerrastodonAccountId) -> Self {
        Self::new(CanvasStore::app_home().for_account(Some(account)))
    }

    /// The portal calls this once after all root and secondary panes have
    /// painted. No individual view owns the shared image queue.
    pub(crate) fn finish_frame(&mut self, ctx: &Context) {
        for editor in self.editors.values_mut() {
            if editor.finish_gesture_pass() {
                ctx.request_repaint();
            }
        }
        if self.textures.has_work() {
            self.textures.finish_pass(ctx, &self.store.assets());
        }
    }

    /// A route can arrive before the editor. Forget an unconsumed request
    /// when the active tab leaves that drawing, including ordinary UI
    /// navigation and switching to pages outside the canvas library.
    fn retain_editor_route(&mut self, active: &PortalTabTarget) {
        self.focus_import &= *active == PortalTabTarget::Page(PortalPage::Excalidraw);
        self.pending_route
            .take_if(|(id, route)| *active != route.view().target(*id));
    }

    fn import_target(&mut self) -> PortalTabTarget {
        self.pending_route = None;
        self.focus_import = true;
        PortalTabTarget::Page(PortalPage::Excalidraw)
    }

    fn editor_target(&mut self, id: CanvasId, request: CanvasEditorRoute) -> PortalTabTarget {
        self.focus_import = false;
        let target = request.view().target(id);
        self.pending_route = Some((id, request));
        target
    }

    pub(super) fn file_target(
        &mut self,
        id: CanvasId,
        command: CanvasFileCommand,
    ) -> PortalTabTarget {
        match command {
            CanvasFileCommand::Open => self.import_target(),
            CanvasFileCommand::Export(format) => {
                self.editor_target(id, CanvasEditorRoute::Export(format, None))
            }
        }
    }

    pub(crate) fn window_route(&mut self, route: &str) -> Result<PortalTabTarget> {
        if route == "import" {
            return Ok(self.import_target());
        }
        if route == "folders" {
            self.focus_import = false;
            self.pending_route = None;
            return Ok(PortalTabTarget::CanvasFolders);
        }
        let (id, section) = route.split_once('/').unwrap_or((route, ""));
        let id = id.parse()?;
        if let Some(request) = CanvasEditorRoute::parse(section)? {
            if let Some(editor) = self.editors.get(&id) {
                request.check(editor)?;
            }
            return Ok(self.editor_target(id, request));
        }
        let view = match section {
            "" | "editor" => CanvasView::Editor,
            "history" => CanvasView::History,
            "export" => CanvasView::Export,
            _ => {
                bail!("Unknown canvas view {section}");
            }
        };
        self.pending_route = None;
        self.focus_import = false;
        Ok(view.target(id))
    }

    pub(crate) fn title(&self, id: CanvasId) -> Option<&str> {
        self.editors
            .get(&id)
            .map(|e| e.summary.title.as_str())
            .or_else(|| {
                self.rows
                    .iter()
                    .find(|r| r.id == id)
                    .map(|r| r.title.as_str())
            })
    }

    pub(crate) fn can_refresh(&self, target: &PortalTabTarget) -> bool {
        self.job.is_none()
            && !self.unseen_failure
            && self.scanning.is_none()
            && match target {
                PortalTabTarget::Canvas { id, .. } => {
                    self.editors.get(id).is_none_or(CanvasEditor::clean)
                }
                _ => true,
            }
    }

    pub(crate) fn refresh(&mut self, target: &PortalTabTarget) {
        if !self.can_refresh(target) {
            return;
        }
        self.load_error.clear();
        self.textures.retry();
        self.error = None;
        self.message = None;
        match target {
            PortalTabTarget::Canvas { id, .. } => {
                self.release(*id);
                self.loading.remove(id);
            }
            PortalTabTarget::CanvasFolders => {
                self.roots = CanvasRefresh::default();
                self.discovery = None;
            }
            PortalTabTarget::Page(PortalPage::Excalidraw) => {
                self.inventory = CanvasRefresh::default()
            }
            _ => {}
        }
    }

    fn release(&mut self, id: CanvasId) {
        if let Some(mut editor) = self.editors.remove(&id)
            && let Some(session) = CanvasSession::take(&mut editor)
        {
            self.sessions.insert(id, session);
        }
    }

    pub(super) fn refresh_visible(
        &mut self,
        ctx: &Context,
        target: &PortalTabTarget,
        background_window: bool,
    ) {
        match *target {
            PortalTabTarget::Page(PortalPage::Excalidraw) => {
                self.inventory
                    .schedule(ctx, &self.store, background_window, CanvasStore::list);
            }
            PortalTabTarget::CanvasFolders => {
                self.roots
                    .schedule(ctx, &self.store, background_window, CanvasStore::folders);
            }
            PortalTabTarget::Canvas { id, .. } => {
                if let Some(editor) = self.editors.get_mut(&id)
                    && editor.clean()
                {
                    editor
                        .head
                        .schedule(ctx, &self.store, background_window, move |store| {
                            store.summary(id)
                        });
                }
            }
            _ => {}
        }
    }

    pub(super) fn ensure(&mut self, ctx: &Context, id: CanvasId) {
        ensure_canvas(
            ctx,
            id,
            &self.store,
            &mut self.editors,
            &mut self.loading,
            &self.load_error,
        );
    }

    pub(super) fn scan(&mut self, worker: &CanvasWorker) {
        if self.scanning.is_some() {
            return;
        }
        let store = self.store.clone();
        let scope = worker.scope.clone();
        self.error = None;
        self.scanning = Some(background_load::launch_context(&worker.ctx, move || {
            store.discover(&scope)
        }));
    }

    pub(super) fn save_copy(
        &mut self,
        worker: &CanvasWorker,
        title: CanvasTitle,
        doc: CanvasDocument,
        recovery: Option<CanvasId>,
    ) {
        self.submit(worker, "Saving drawing copy", move |store| {
            let snapshot = Box::new(store.save_copy(title, &doc)?);
            Ok(match recovery {
                Some(id) => CanvasResult::Recovered(id, snapshot),
                None => CanvasResult::Opened(snapshot),
            })
        });
    }

    pub(super) fn submit(
        &mut self,
        worker: &CanvasWorker,
        label: &'static str,
        task: impl FnOnce(&CanvasStore) -> Result<CanvasResult> + Send + 'static,
    ) {
        self.submit_scoped(worker, label, move |store, scope| {
            scope.with_deferral(label, |_| task(store))
        });
    }

    pub(super) fn submit_scoped(
        &mut self,
        worker: &CanvasWorker,
        label: &'static str,
        task: impl FnOnce(&CanvasStore, &CancellationScope) -> Result<CanvasResult> + Send + 'static,
    ) {
        if self.job.is_some() {
            return;
        }
        self.error = None;
        self.message = None;
        self.unseen_failure = false;
        match worker.launch(label, task) {
            Ok(rx) => self.job = Some(rx),
            Err(e) => self.error = Some(format!("{e:#}")),
        }
    }

    pub(super) fn record_origin(&mut self, tabs: &PortalTabs) {
        self.origin = Some((tabs.active_id(), tabs.active_meta().generation));
    }

    pub(super) fn at_origin(&self, tabs: &PortalTabs) -> bool {
        self.origin == Some((tabs.active_id(), tabs.active_meta().generation))
    }

    pub(super) fn receive(&mut self, worker: &CanvasWorker) -> Option<CanvasId> {
        if let Some(inventory) = self.inventory.receive() {
            self.read_errors = inventory.errors;
            for row in &inventory.documents {
                if self
                    .editors
                    .get(&row.id)
                    .is_some_and(|editor| editor.outdated(row))
                {
                    self.release(row.id);
                }
            }
            self.rows = inventory.documents;
        }
        if let Some(folders) = self.roots.receive()
            && self.folders != folders
        {
            self.discovery = None;
            self.scanning = None;
            self.folders = folders;
        }
        self.loading.retain(|&id, rx| {
            let Some(result) = background_load::receive(rx) else {
                return true;
            };
            match result {
                Ok(snapshot) => {
                    let mut editor = CanvasEditor::new(snapshot);
                    if let Some(session) = self.sessions.remove(&id) {
                        session.restore(&mut editor);
                    }
                    self.editors.insert(id, editor);
                }
                Err(e) => {
                    self.load_error.insert(id, format!("{e:#}"));
                }
            }
            false
        });
        if let Some(result) = background_load::receive(&mut self.scanning) {
            match result {
                Ok(data) => self.discovery = Some(data),
                Err(e) => self.error = Some(format!("{e:#}")),
            }
        }
        let mut reorder = false;
        let mut release = Vec::new();
        for (&id, editor) in &mut self.editors {
            let visible = std::mem::take(&mut editor.visible_last_pass);
            if let Some(head) = editor.head.receive()
                && editor.outdated(&head)
            {
                release.push(id);
                continue;
            }
            if editor.saving {
                let previous = editor.summary.revision.number;
                editor.poll(&mut self.textures);
                // The writer already has the new summary. Never rescan all
                // drawings just to update a selected element or camera.
                if previous != editor.summary.revision.number || !editor.saving {
                    if self.inventory.pending() {
                        self.inventory = CanvasRefresh::default();
                    }
                    if let Some(row) = self.rows.iter_mut().find(|row| row.id == id)
                        && row.revision.number <= editor.summary.revision.number
                        && editor.conflict.is_none()
                        && editor.summary.viewport == editor.doc.viewport
                    {
                        reorder |= row.revision != editor.summary.revision;
                        row.clone_from(&editor.summary);
                    }
                }
            }
            editor.finish(worker);
            // The first input after an idle period must not evict the very
            // drawing that was still on screen when rendering stopped.
            if !visible
                && editor.clean()
                && editor.last_visible.elapsed() >= Duration::from_secs(45)
            {
                release.push(id);
            }
        }
        for id in release {
            self.release(id);
        }
        if reorder {
            self.rows.sort_by_key(CanvasSummary::recent_first);
        }
        if let Some(result) = background_load::receive(&mut self.job) {
            self.origin = None;
            match result {
                Ok(CanvasResult::Opened(snapshot)) => {
                    self.inventory = CanvasRefresh::default();
                    let id = snapshot.summary.id;
                    self.editors.insert(id, CanvasEditor::new(*snapshot));
                    self.name.clear();
                    self.import_path.clear();
                    return Some(id);
                }
                Ok(CanvasResult::Recovered(original, snapshot)) => {
                    self.inventory = CanvasRefresh::default();
                    // Release the conflicted editor only after the new head
                    // has been published. The external edit stays untouched.
                    let id = snapshot.summary.id;
                    let mut editor = CanvasEditor::new(*snapshot);
                    if let Some(previous) = self.editors.remove(&original) {
                        editor.resume_input(previous);
                        editor.finish(worker);
                    }
                    self.editors.insert(id, editor);
                    return Some(id);
                }
                Ok(CanvasResult::Folders(folders)) => {
                    self.roots = CanvasRefresh::fresh();
                    self.folders = folders;
                    self.folder_path.clear();
                    self.discovery = None;
                }
                Ok(CanvasResult::Exported(receipt)) => {
                    self.message = Some(format!(
                        "Created {} · r{}\n{}",
                        receipt.path.display(),
                        receipt.revision,
                        receipt.warnings.join("\n")
                    ));
                }
                Err(e) => {
                    self.unseen_failure = true;
                    self.error = Some(format!("{e:#}"));
                }
            }
        }
        None
    }
}

pub(super) fn ensure_canvas(
    ctx: &Context,
    id: CanvasId,
    store: &CanvasStore,
    editors: &mut HashMap<CanvasId, CanvasEditor>,
    loading: &mut HashMap<CanvasId, Task<CanvasSnapshot>>,
    load_error: &HashMap<CanvasId, String>,
) {
    if let Some(editor) = editors.get_mut(&id) {
        editor.last_visible = Instant::now();
        editor.visible_last_pass = true;
        return;
    }
    if load_error.contains_key(&id)
        || loading.contains_key(&id)
        || loading.len() >= CONCURRENT_OPENS
    {
        return;
    }
    let store = store.clone();
    loading.insert(
        id,
        Some(background_load::launch_context(ctx, move || store.open(id))),
    );
}

pub(crate) fn poll(app: &mut MyApp, ctx: &Context) {
    app.canvases.retain_editor_route(app.tabs.active());
    if app.canvases.editors.is_empty()
        && !app.canvases.inventory.pending()
        && !app.canvases.roots.pending()
        && app.canvases.job.is_none()
        && app.canvases.loading.is_empty()
        && app.canvases.scanning.is_none()
    {
        return;
    }
    let worker = CanvasWorker::new(app, ctx);
    // The user may have changed drawings, closed the tab or visited the
    // same address again before an import or recovery finishes.
    let at_origin = app.canvases.at_origin(&app.tabs);
    if let Some(id) = app.canvases.receive(&worker) {
        let target = CanvasView::Editor.target(id);
        if at_origin {
            app.navigate_current_tab(target);
        } else {
            app.open_background_tab(target);
        }
    }
}

#[cfg(test)]
mod navigation_tests {
    use super::*;

    #[test]
    fn window_routes_open_managed_drawings_only() -> Result<()> {
        let id = CanvasId::new();
        let temp = tempfile::tempdir()?;
        let mut library = CanvasLibrary::new(CanvasStore::new(temp.path().to_owned()));
        for view in [CanvasView::Editor, CanvasView::Export, CanvasView::History] {
            let target = library.window_route(&format!("{id}/{}", view.label().to_lowercase()))?;
            assert_eq!(target, view.target(id));
            assert_eq!(target.page(), PortalPage::Excalidraw);
            let restored: PortalTabTarget = facet_json::from_str(&facet_json::to_string(&target)?)?;
            assert_eq!(restored, target);
        }
        let query = "Review design/Plan";
        let target = library.window_route(&format!("{id}/find/{query}"))?;
        assert_eq!(target, CanvasView::Editor.target(id));
        assert!(!facet_json::to_string(&target)?.contains(query));
        assert_eq!(
            library.pending_route,
            Some((id, CanvasEditorRoute::Find(query.into())))
        );
        assert!(library.window_route("../not-a-document").is_err());
        assert!(library.window_route(&format!("{id}/open.exe")).is_err());
        assert!(
            library
                .window_route(&format!("{id}/find/bad\nquery"))
                .is_err()
        );
        assert_eq!(
            library.pending_route,
            Some((id, CanvasEditorRoute::Find(query.into())))
        );
        let crop = library.window_route(&format!("{id}/crop"))?;
        assert_eq!(crop, CanvasView::Editor.target(id));
        assert!(!facet_json::to_string(&crop)?.contains("crop"));
        assert_eq!(library.pending_route, Some((id, CanvasEditorRoute::Crop)));
        assert!(
            library
                .window_route(&format!("{id}/crop/unexpected"))
                .is_err()
        );
        library.window_route("folders")?;
        assert!(library.pending_route.is_none());
        Ok(())
    }

    #[test]
    fn leaving_a_loading_drawing_drops_the_pending_jump() -> Result<()> {
        let id = CanvasId::new();
        let temp = tempfile::tempdir()?;
        let mut library = CanvasLibrary::new(CanvasStore::new(temp.path().to_owned()));
        let mut tabs = PortalTabs::default();
        for next in [
            PortalTabTarget::Page(PortalPage::Home),
            CanvasView::Export.target(id),
            CanvasView::Editor.target(CanvasId::new()),
        ] {
            let target = library.window_route(&format!("{id}/find/Release"))?;
            tabs.open(target.clone());
            library.retain_editor_route(tabs.active());
            assert!(library.pending_route.is_some());
            let background = tabs.open_background(next);
            library.retain_editor_route(tabs.active());
            assert!(library.pending_route.is_some());
            tabs.select(tabs.index_of(background).unwrap());
            library.retain_editor_route(tabs.active());
            tabs.open(target);
            library.retain_editor_route(tabs.active());
            assert!(library.pending_route.is_none());
        }
        Ok(())
    }
}
