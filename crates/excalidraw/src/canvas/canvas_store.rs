use super::CanvasAction;
use super::CanvasAssets;
use super::CanvasDocument;
use super::CanvasHistoryAction;
use super::CanvasId;
use super::CanvasInventory;
use super::CanvasRevision;
use super::CanvasScene;
use super::CanvasSnapshot;
use super::CanvasSummary;
use super::CanvasWriteFailure;
use super::canvas_assets::publish_atomic;
use cloud_terrastodon_auth_types::CloudTerrastodonAccountId;
use cloud_terrastodon_pathing::AppDir;
use eyre::Context;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;
use jiff::Timestamp;
use std::collections::HashMap;
use std::collections::HashSet;
use std::fs;
use std::fs::File;
use std::fs::OpenOptions;
use std::fs::TryLockError;
use std::io::Write;
use std::path::Path;
use std::path::PathBuf;
use teamy_cancellation::CancellationScope;

/// Native, profile-local library. Only the atomic head selects a committed
/// revision. A failed write can leave unreferenced bytes, never a head that
/// points to a partially written scene. Files picked for import are read-only.
#[derive(Clone, Debug)]
pub struct CanvasStore {
    pub directory: PathBuf,
}

impl CanvasStore {
    pub fn app_home() -> Self {
        Self::new(AppDir::Config.join("canvases"))
    }

    pub fn new(directory: PathBuf) -> Self {
        Self { directory }
    }

    /// A scoped executor and its desktop workspace must see the same local
    /// drawings, discovery roots and asset files, isolated from other accounts.
    pub fn for_account(mut self, demo: Option<CloudTerrastodonAccountId>) -> Self {
        if let Some(id) = demo {
            self.directory = self.directory.join("demo").join(id.to_string());
        }
        self
    }

    pub fn assets(&self) -> CanvasAssets {
        CanvasAssets {
            directory: self.directory.join("assets"),
        }
    }

    fn document_dir(&self, id: CanvasId) -> PathBuf {
        self.directory.join("documents").join(id.to_string())
    }

    fn scene_path(&self, id: CanvasId, scene: u64) -> PathBuf {
        self.document_dir(id).join(format!("scene-{scene}.json"))
    }

    fn revision_path(&self, id: CanvasId, revision: u64) -> PathBuf {
        self.document_dir(id)
            .join(format!("revision-{revision}.json"))
    }

    pub fn create(
        &self,
        title: String,
        source: Option<PathBuf>,
        scene: CanvasScene,
    ) -> Result<CanvasSnapshot> {
        let change = if source.is_some() { "Import" } else { "Create" };
        self.create_document(title, source, CanvasDocument::open(scene)?, change)
    }

    /// Fork the displayed drawing within this library, including an unsaved
    /// edit after a writer conflict. Reuse immutable original assets, preserve
    /// the viewport and start a separate history without touching the source.
    pub fn save_copy(&self, title: String, document: &CanvasDocument) -> Result<CanvasSnapshot> {
        self.create_document(title, None, document.clone(), "Copy")
    }

    pub(super) fn create_document(
        &self,
        title: String,
        source: Option<PathBuf>,
        mut document: CanvasDocument,
        change: &str,
    ) -> Result<CanvasSnapshot> {
        let title = title.trim().to_owned();
        ensure!(!title.is_empty(), "Give the canvas a name");
        document.viewport.validate()?;
        document.selection.clear();
        let id = CanvasId::new();
        let directory = self.document_dir(id);
        fs::create_dir_all(self.directory.join("documents"))?;
        fs::create_dir(&directory)?;
        let revision = CanvasRevision {
            number: 0,
            saved_at: Timestamp::now(),
            change: change.into(),
            scene: 0,
            undo: None,
            redo: None,
        };
        let summary = CanvasSummary {
            id,
            title,
            source,
            revision,
            elements: document.drawing().elements.len(),
            viewport: document.viewport,
            selection: Vec::new(),
            warnings: document.drawing().warnings.clone(),
        };
        save(&self.scene_path(id, 0), document.scene())?;
        save(&self.revision_path(id, 0), &summary.revision)?;
        save(&directory.join("head.json"), &summary)?;
        Ok(CanvasSnapshot { summary, document })
    }

    pub fn list(&self) -> Result<CanvasInventory> {
        let root = self.directory.join("documents");
        let mut inventory = CanvasInventory::default();
        if !root.try_exists()? {
            return Ok(inventory);
        }
        for entry in fs::read_dir(&root).wrap_err_with(|| format!("Listing {}", root.display()))? {
            let entry = match entry {
                Ok(entry) => entry,
                Err(e) => {
                    inventory.errors.push(format!("{} · {e}", root.display()));
                    continue;
                }
            };
            let Ok(id) = entry.file_name().to_string_lossy().parse::<CanvasId>() else {
                continue;
            };
            match self.list_entry(entry, id) {
                Ok(Some(item)) => inventory.documents.push(item),
                Ok(None) => {}
                Err(e) => inventory.errors.push(format!("{id} · {e:#}")),
            }
        }
        inventory.documents.sort_by_key(CanvasSummary::recent_first);
        inventory.errors.sort();
        Ok(inventory)
    }

    fn list_entry(&self, entry: fs::DirEntry, id: CanvasId) -> Result<Option<CanvasSummary>> {
        // A create in progress has no head until the first scene and revision
        // are durable. Do not mistake that publication window for corruption.
        if !entry.file_type()?.is_dir() || !entry.path().join("head.json").try_exists()? {
            return Ok(None);
        }
        self.summary(id).map(Some)
    }

    pub fn summary(&self, id: CanvasId) -> Result<CanvasSummary> {
        let summary: CanvasSummary = read(&self.document_dir(id).join("head.json"))?;
        ensure!(summary.id == id, "Mismatched canvas identity");
        summary.viewport.validate()?;
        Ok(summary)
    }

    pub fn open(&self, id: CanvasId) -> Result<CanvasSnapshot> {
        self.open_at(id, None)
    }

    /// Read a committed revision, even on a branch the user undid. The viewport
    /// belongs to the drawing, independent of its timeline. A prior scene may
    /// lack selected elements, so a historical inspection starts unselected.
    pub fn open_at(&self, id: CanvasId, revision: Option<u64>) -> Result<CanvasSnapshot> {
        let mut summary = self.summary(id)?;
        let previous = revision.filter(|&n| n != summary.revision.number);
        if let Some(n) = previous {
            summary.revision = self.read_revision(&summary, n)?;
            summary.selection.clear();
        }
        let mut document =
            CanvasDocument::open(read(&self.scene_path(id, summary.revision.scene))?)?;
        document.viewport = summary.viewport;
        // An older CT head can contain a directly selected bound label.
        // Normalize it for editing while retaining the exact stored summary
        // as the concurrency token until the next successful commit.
        if !summary.selection.is_empty() {
            let editable = document
                .drawing()
                .elements
                .iter()
                .filter(|item| !item.locked)
                .map(|item| (&item.id, item.selection_id()))
                .collect::<HashMap<_, _>>();
            let mut seen = HashSet::new();
            document.selection = summary
                .selection
                .iter()
                .filter_map(|id| {
                    let &owner = editable.get(id)?;
                    (editable.contains_key(owner) && seen.insert(owner)).then(|| owner.clone())
                })
                .collect();
        }
        if previous.is_some() {
            summary.elements = document.drawing().elements.len();
            summary.warnings.clone_from(&document.drawing().warnings);
        }
        Ok(CanvasSnapshot { summary, document })
    }

    fn read_revision(&self, head: &CanvasSummary, n: u64) -> Result<CanvasRevision> {
        ensure!(n <= head.revision.number, "Unknown revision {n}");
        let revision: CanvasRevision = read(&self.revision_path(head.id, n))?;
        ensure!(
            revision.number == n && revision.scene <= n,
            "Invalid canvas revision r{n}"
        );
        Ok(revision)
    }

    pub fn history(&self, id: CanvasId) -> Result<Vec<CanvasRevision>> {
        let summary = self.summary(id)?;
        (0..=summary.revision.number)
            .rev()
            .map(|n| self.read_revision(&summary, n))
            .collect()
    }

    fn lock(&self, base: &CanvasSummary) -> Result<File> {
        let file = lock(&self.document_dir(base.id).join("writer.lock"))?;
        ensure!(
            self.summary(base.id)?.same_head(base),
            "The canvas has changed in another editor. Refresh before editing again."
        );
        Ok(file)
    }

    /// Layout follows the active pane automatically. A stale preview must
    /// never overwrite a newer view or claim that a user edit was lost.
    /// Keep the writer's original base on a missed update. A later real edit
    /// must still compare against the drawing the user actually saw.
    pub fn save_editor_view(
        &self,
        base: &CanvasSnapshot,
        doc: CanvasDocument,
    ) -> Result<CanvasSnapshot> {
        ensure!(
            doc.same_content(&base.document),
            "View update contains a drawing edit"
        );
        let old = base.document.viewport;
        if doc.selection != base.document.selection
            || doc.viewport.center != old.center
            || doc.viewport.zoom != old.zoom
        {
            return self.commit(base, doc, "View");
        }
        doc.viewport.validate()?;
        let file = open_lock(&self.document_dir(base.summary.id).join("writer.lock"))?;
        match file.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => return Ok(base.clone()),
            Err(TryLockError::Error(e)) => return Err(e).wrap_err("Saving canvas layout"),
        }
        if !self.summary(base.summary.id)?.same_head(&base.summary) {
            return Ok(base.clone());
        }
        self.commit_head(base.summary.clone(), doc)
    }

    /// Persist a single UI gesture or an atomic CLI action batch. The
    /// caller supplies its displayed base to detect concurrent writers.
    pub fn commit(
        &self,
        base: &CanvasSnapshot,
        document: CanvasDocument,
        label: &str,
    ) -> Result<CanvasSnapshot> {
        document.viewport.validate()?;
        match self.publish_edit(base, &document, label) {
            Ok(summary) => Ok(CanvasSnapshot { summary, document }),
            Err(error) => Err(error.wrap_err(CanvasWriteFailure::edit(document))),
        }
    }

    fn publish_edit(
        &self,
        base: &CanvasSnapshot,
        document: &CanvasDocument,
        label: &str,
    ) -> Result<CanvasSummary> {
        let _lock = self.lock(&base.summary)?;
        let mut summary = base.summary.clone();
        if !document.same_content(&base.document) {
            let number = next_step(&summary.revision)?;
            summary.revision = CanvasRevision {
                number,
                saved_at: Timestamp::now(),
                change: label.into(),
                scene: number,
                undo: Some(summary.revision.number),
                redo: None,
            };
            save(&self.scene_path(summary.id, number), document.scene())?;
            save(&self.revision_path(summary.id, number), &summary.revision)?;
        }
        self.publish_head(summary, document)
    }

    fn commit_head(
        &self,
        summary: CanvasSummary,
        document: CanvasDocument,
    ) -> Result<CanvasSnapshot> {
        let summary = self.publish_head(summary, &document)?;
        Ok(CanvasSnapshot { summary, document })
    }

    fn publish_head(
        &self,
        mut summary: CanvasSummary,
        document: &CanvasDocument,
    ) -> Result<CanvasSummary> {
        summary.viewport = document.viewport;
        summary.selection.clone_from(&document.selection);
        summary.elements = document.drawing().elements.len();
        summary.warnings.clone_from(&document.drawing().warnings);
        save(&self.document_dir(summary.id).join("head.json"), &summary)?;
        Ok(summary)
    }

    pub fn apply(&self, base: &CanvasSnapshot, actions: &[CanvasAction]) -> Result<CanvasSnapshot> {
        ensure!(!actions.is_empty(), "Specify at least one canvas action");
        let next = base.document.apply(actions)?;
        let label = CanvasAction::label(actions);
        self.commit(base, next, label)
    }

    pub fn change_history(
        &self,
        base: &CanvasSnapshot,
        action: CanvasHistoryAction,
    ) -> Result<CanvasSnapshot> {
        let target = action
            .target(&base.summary.revision)
            .map_err(|reason| eyre!(reason))?;
        ensure!(
            target <= base.summary.revision.number,
            "Unknown revision {target}"
        );
        self.publish_history(base, action, target)
            .wrap_err(CanvasWriteFailure::history())
    }

    fn publish_history(
        &self,
        base: &CanvasSnapshot,
        action: CanvasHistoryAction,
        target: u64,
    ) -> Result<CanvasSnapshot> {
        let _lock = self.lock(&base.summary)?;
        let mut summary = base.summary.clone();
        let current = &summary.revision;
        let prior = self.read_revision(&summary, target)?;
        let mut document = CanvasDocument::open(read(&self.scene_path(summary.id, prior.scene))?)?;
        document.viewport = base.document.viewport;
        let (label, undo, redo) = match action {
            CanvasHistoryAction::Undo => ("Undo", prior.undo, Some(current.number)),
            CanvasHistoryAction::Redo => ("Redo", Some(current.number), prior.redo),
            CanvasHistoryAction::Restore(_) => ("Restore", Some(current.number), None),
        };
        let number = next_step(current)?;
        summary.revision = CanvasRevision {
            number,
            saved_at: Timestamp::now(),
            change: format!("{label} to r{target}"),
            scene: prior.scene,
            undo,
            redo,
        };
        save(&self.revision_path(summary.id, number), &summary.revision)?;
        self.commit_head(summary, document)
    }
}

/// Keep preparation interruptible. Standalone library callers can complete
/// synchronously. A tracked job must still be active before the first write.
/// The callback owns just the synchronous write, with no nested requests.
pub(super) fn publish_when_ready<T>(
    scope: Option<&CancellationScope>,
    reason: &'static str,
    write: impl FnOnce() -> Result<T>,
) -> Result<T> {
    match scope {
        Some(scope) => scope.with_deferral(reason, |_| write()),
        None => write(),
    }
}

fn next_step(current: &CanvasRevision) -> Result<u64> {
    current
        .number
        .checked_add(1)
        .ok_or_else(|| eyre!("No further canvas revisions available"))
}

fn open_lock(path: &Path) -> Result<File> {
    OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
        .wrap_err_with(|| format!("Opening canvas lock {}", path.display()))
}

/// Serialize user writes on their blocking worker. A brief overlap alone
/// does not lose an edit. Compare the actual head after acquiring the lock.
pub(super) fn lock(path: &Path) -> Result<File> {
    let file = open_lock(path)?;
    file.lock()
        .wrap_err_with(|| format!("Locking {}", path.display()))?;
    Ok(file)
}

pub(super) fn read<T: Facet<'static>>(path: &Path) -> Result<T> {
    let json = fs::read_to_string(path).wrap_err_with(|| format!("Reading {}", path.display()))?;
    facet_json::from_str(&json).wrap_err_with(|| format!("Opening {}", path.display()))
}

pub(super) fn save<'a, T: Facet<'a>>(path: &Path, value: &T) -> Result<()> {
    publish_atomic(path, true, |file| {
        file.write_all(facet_json::to_string(value)?.as_bytes())?;
        file.as_file().sync_all()?;
        Ok(())
    })
}

#[cfg(test)]
#[path = "canvas_store_tests.rs"]
mod tests;
