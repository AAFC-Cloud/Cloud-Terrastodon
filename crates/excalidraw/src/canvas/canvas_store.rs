use super::CanvasAction;
use super::CanvasAssets;
use super::CanvasDocument;
use super::CanvasHistoryAction;
use super::CanvasId;
use super::CanvasRevision;
use super::CanvasScene;
use super::CanvasSnapshot;
use super::CanvasSummary;
use super::canvas_assets::publish;
use cloud_terrastodon_pathing::AppDir;
use eyre::Context;
use eyre::Result;
use eyre::ensure;
use eyre::eyre;
use facet::Facet;
use jiff::Timestamp;
use std::cmp::Reverse;
use std::fs;
use std::fs::File;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;
use std::path::PathBuf;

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
        let title = title.trim().to_owned();
        ensure!(!title.is_empty(), "Give the canvas a name");
        let document = CanvasDocument::open(scene)?;
        let id = CanvasId::new();
        let directory = self.document_dir(id);
        fs::create_dir_all(self.directory.join("documents"))?;
        fs::create_dir(&directory)?;
        let revision = CanvasRevision {
            number: 0,
            saved_at: Timestamp::now(),
            change: if source.is_some() { "Import" } else { "Create" }.into(),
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

    pub fn list(&self) -> Result<Vec<CanvasSummary>> {
        let root = self.directory.join("documents");
        if !root.try_exists()? {
            return Ok(Vec::new());
        }
        let mut rows = Vec::new();
        for entry in fs::read_dir(root)? {
            let entry = entry?;
            if !entry.file_type()?.is_dir() {
                continue;
            }
            let Ok(id) = entry.file_name().to_string_lossy().parse::<CanvasId>() else {
                continue;
            };
            if entry.path().join("head.json").try_exists()? {
                rows.push(self.summary(id)?);
            }
        }
        rows.sort_by_key(|item| Reverse((item.revision.saved_at, item.id)));
        Ok(rows)
    }

    pub fn summary(&self, id: CanvasId) -> Result<CanvasSummary> {
        let summary: CanvasSummary = read(&self.document_dir(id).join("head.json"))?;
        ensure!(summary.id == id, "Mismatched canvas identity");
        summary.viewport.validate()?;
        Ok(summary)
    }

    pub fn open(&self, id: CanvasId) -> Result<CanvasSnapshot> {
        let summary = self.summary(id)?;
        let mut document =
            CanvasDocument::open(read(&self.scene_path(id, summary.revision.scene))?)?;
        document.viewport = summary.viewport;
        document.selection.clone_from(&summary.selection);
        Ok(CanvasSnapshot { summary, document })
    }

    pub fn history(&self, id: CanvasId) -> Result<Vec<CanvasRevision>> {
        let summary = self.summary(id)?;
        (0..=summary.revision.number)
            .rev()
            .map(|n| read(&self.revision_path(id, n)))
            .collect()
    }

    fn lock(&self, base: &CanvasSummary) -> Result<File> {
        let file = lock(&self.document_dir(base.id).join("writer.lock"))?;
        let head = self.summary(base.id)?;
        ensure!(
            head == *base,
            "The canvas has changed in another editor. Refresh before editing again."
        );
        Ok(file)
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
        self.commit_head(summary, document)
    }

    fn commit_head(
        &self,
        mut summary: CanvasSummary,
        document: CanvasDocument,
    ) -> Result<CanvasSnapshot> {
        summary.viewport = document.viewport;
        summary.selection.clone_from(&document.selection);
        summary.elements = document.drawing().elements.len();
        summary.warnings.clone_from(&document.drawing().warnings);
        save(&self.document_dir(summary.id).join("head.json"), &summary)?;
        Ok(CanvasSnapshot { summary, document })
    }

    pub fn apply(&self, base: &CanvasSnapshot, actions: &[CanvasAction]) -> Result<CanvasSnapshot> {
        ensure!(!actions.is_empty(), "Specify at least one canvas action");
        let next = base.document.apply(actions)?;
        let label = match actions {
            [CanvasAction::Shape { .. }] => "Draw shape",
            [CanvasAction::Path { .. }] => "Draw path",
            [CanvasAction::Text { .. }] => "Add text",
            [CanvasAction::Reference { .. }] => "Insert reference",
            [CanvasAction::Style { .. }] => "Change style",
            [CanvasAction::Move { .. }] => "Move",
            [CanvasAction::Delete] => "Delete",
            [CanvasAction::Resize { .. }] => "Resize",
            [CanvasAction::SetPoint { .. }] => "Edit path",
            [CanvasAction::SetText { .. }] => "Edit text",
            [CanvasAction::Duplicate { .. }] => "Duplicate",
            _ => "Edit canvas",
        };
        self.commit(base, next, label)
    }

    pub fn change_history(
        &self,
        base: &CanvasSnapshot,
        action: CanvasHistoryAction,
    ) -> Result<CanvasSnapshot> {
        let _lock = self.lock(&base.summary)?;
        let mut summary = base.summary.clone();
        let current = &summary.revision;
        let target = match action {
            CanvasHistoryAction::Undo => current.undo.ok_or_else(|| eyre!("Nothing to undo"))?,
            CanvasHistoryAction::Redo => current.redo.ok_or_else(|| eyre!("Nothing to redo"))?,
            CanvasHistoryAction::Restore(n) => n,
        };
        ensure!(target <= current.number, "Unknown revision {target}");
        let prior: CanvasRevision = read(&self.revision_path(summary.id, target))?;
        let mut document = CanvasDocument::open(read(&self.scene_path(summary.id, prior.scene))?)?;
        document.viewport = base.document.viewport;
        let (undo, redo) = match action {
            CanvasHistoryAction::Undo => (prior.undo, Some(current.number)),
            CanvasHistoryAction::Redo => (Some(current.number), prior.redo),
            CanvasHistoryAction::Restore(_) => (Some(current.number), None),
        };
        let number = next_step(current)?;
        summary.revision = CanvasRevision {
            number,
            saved_at: Timestamp::now(),
            change: format!("{action:?} to r{target}"),
            scene: prior.scene,
            undo,
            redo,
        };
        save(&self.revision_path(summary.id, number), &summary.revision)?;
        self.commit_head(summary, document)
    }
}

fn next_step(current: &CanvasRevision) -> Result<u64> {
    current
        .number
        .checked_add(1)
        .ok_or_else(|| eyre!("No further canvas revisions available"))
}

pub(super) fn lock(path: &Path) -> Result<File> {
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)?;
    file.try_lock()
        .wrap_err("Another writer is saving. Try again after that save completes.")?;
    Ok(file)
}

pub(super) fn read<T: Facet<'static>>(path: &Path) -> Result<T> {
    let json = fs::read_to_string(path).wrap_err_with(|| format!("Reading {}", path.display()))?;
    facet_json::from_str(&json).wrap_err_with(|| format!("Opening {}", path.display()))
}

pub(super) fn save<'a, T: Facet<'a>>(path: &Path, value: &T) -> Result<()> {
    publish(path, true, |file| {
        file.write_all(facet_json::to_string(value)?.as_bytes())?;
        Ok(())
    })
}

#[cfg(test)]
#[path = "canvas_store_tests.rs"]
mod tests;
