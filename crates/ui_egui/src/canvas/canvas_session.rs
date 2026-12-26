use super::canvas_editor::CanvasEditor;
use super::canvas_export_form::CanvasExportForm;
use super::canvas_timeline::CanvasTimeline;
use super::canvas_tool::CanvasTool;

/// Keep only the user's choices when a clean scene is released. In particular,
/// don't retain revision snapshots, original assets, old jobs or geometry.
#[derive(Default, PartialEq)]
pub(super) struct CanvasSession {
    tool: CanvasTool,
    zen: bool,
    locked: bool,
    curved: bool,
    export: CanvasExportForm,
    selected_revision: Option<u64>,
    saved_view: bool,
    error: Option<String>,
    find: Option<String>,
}

impl CanvasSession {
    pub fn take(editor: &mut CanvasEditor) -> Option<Self> {
        let session = Self {
            tool: editor.tool,
            zen: editor.zen,
            locked: editor.locked,
            curved: editor.curved,
            export: std::mem::take(&mut editor.export),
            selected_revision: editor.timeline.selected_revision(),
            saved_view: editor.timeline.current_view,
            error: editor.error.take(),
            find: editor
                .find
                .open
                .then(|| std::mem::take(&mut editor.find.query)),
        };
        (session != Self::default()).then_some(session)
    }

    pub fn restore(self, editor: &mut CanvasEditor) {
        editor.tool = self.tool;
        editor.zen = self.zen;
        editor.locked = self.locked;
        editor.curved = self.curved;
        editor.export = self.export;
        editor.timeline = CanvasTimeline::reopen(self.selected_revision, self.saved_view);
        editor.error = self.error;
        if let Some(query) = self.find {
            editor.find.restore(query);
        }
    }
}
